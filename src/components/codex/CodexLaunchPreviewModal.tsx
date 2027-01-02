import { getCodexLocalAccessState, updateCodexLocalAccessModelRules } from "../../services/codexLocalAccessService";
import { QuickActions } from "../quick-actions/QuickActions";
import { CodexAccountPlanBadge } from "./CodexAccountPlanBadge";
import { CodexConfigMaintenance } from './CodexConfigMaintenance';
import type { CodexServiceModelScope } from "../../utils/codexModelRoutingValue";
import { acpSource, formatAcpCodexError } from "../../services/acpCodexService";
import { useCodexPlatformLaunch } from "./useCodexPlatformLaunch";
import { resolveCodexAccountDisplayName } from "../../utils/codexAccountDisplayName";
import { isCodexLaunchCancelled } from '../../utils/codexLaunchCancellation';
import {
  ArrowRight,
  ArrowLeftRight,
  Database,
  CalendarClock,
  PanelTopClose,
  Power,
  Pencil,
  Tag,
  FileText,
  Upload,
  UserPlus,
  BarChart3,
  Check,
  ChevronDown,
  CircleAlert,
  ImagePlus,
  Minimize2,
  KeyRound,
  Link2,
  Play,
  RefreshCw,
  Route,
  Save,
  Server,
  SlidersHorizontal,
  Terminal,
  UserRound,
  Wrench,
  X,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { CodexVisibleModelPicker } from "./CodexVisibleModelPicker";
import { confirm as confirmDialog } from "@tauri-apps/plugin-dialog";
import { useEscCloseTopmost } from "../../hooks/useEscClose";
import { useModalFocusTrap } from "../../hooks/useModalFocusTrap";
import { resolveStoredCompactLimitInput } from "../../utils/codexModelContext";
import {
  saveCodexInstanceQuickConfig,
  saveCodexInstanceModelCatalog,
  saveCodexInstanceConfiguration,
  updateInstance as updateCodexInstance,
} from "../../services/codexInstanceService";
import {
  CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT,
  getCachedCodexLaunchPreviewConfig,
  loadCodexLaunchPreviewConfig,
  rememberCodexLaunchPreviewConfig,
} from "../../services/codexLaunchPreviewConfigService";
import {
  codexLaunchPreviewInstanceConfigKey,
  codexLaunchPreviewQuickConfigKey,
} from "../../utils/codexLaunchPreviewConfig";
import { readCodexAccountForEditing, useCodexAccountStore } from "../../stores/useCodexAccountStore";
import { useAccountFormLoad } from "../../hooks/useAccountFormLoad";
import { useCodexInstanceStore } from "../../stores/useCodexInstanceStore";
import { CODEX_API_SERVICE_BIND_ID, type CodexInstanceApiRoute, type CodexRoutingCatalog, type CodexInstanceModelRouting } from "../../types/instance";
import {
  CodexModelRoutingFields,
  buildCodexModelRoutingValue,
  createCodexModelSourceResolver,
  collectRouteUpstreamModels,
  eligibleCodexModelRoutingAccounts,
  normalizeCodexModelRoutingRoutes,
  shortCodexRouteAccountLabel,
  projectRoutingCatalog,
  toggleRouteModelInRoutes,
} from "./CodexModelRoutingFields";

import { requestCodexOpenAddAccount } from "../../utils/codexAddAccountRequest";
import { areCodexModelRoutingsEqual, resolveRoutingCatalog } from "../../utils/codexModelRoutingValue";
import {
  resolveInstanceEffectiveBindAccountId,
  resolveLaunchPreviewRoutingBaseAccount,
  resolveLaunchPreviewRoutingBindAccountId,
} from "../../utils/codexLaunchPreviewRoutingBinding";
import type {
  CodexAccount,
  CodexExperimentalModelDefinition,
  CodexQuickConfig,
} from "../../types/codex";
import {
  formatCodexLoginProvider,
  getCodexAuthMetadata,
  getCodexSkydiveUsage,
  getCodexSubscriptionPresentationForAccount,
  isCodexAccountDisplayCache,
  isCodexApiKeyAccount,
  isStandardCodexOAuthAccount,
} from "../../types/codex";
import {
  DEEPSEEK_ACCESS_MODE_CDP,
  DEEPSEEK_ACCESS_MODE_DIRECT,
  DEEPSEEK_ACCESS_MODE_GATEWAY,
  codexProviderAccessModes,
  isDeepSeekAccount,
  resolveCodexProviderAccessMode,
  type DeepSeekAccessMode,
} from "../../utils/codexDeepSeekAccess";
import { useCodexImageModelConfig } from "./useCodexImageModelConfig";
import { eligibleImageAccountIds, configuredImageAccountIds, resolveImageAccountModel, selectedImageAccountModels } from "../../utils/codexImageAccounts";
import { CodexImageAccountPickerModal } from "./CodexImageAccountPickerModal";
import { useCodexManualRefresh } from "./useCodexManualRefresh";
import { getCodexJwtExpiration } from "../../utils/codexSwitchAuthFailure";
import type { UnifiedQuotaMetric } from "../../presentation/platformAccountPresentation";
import { buildCodexAccountPresentation } from "../../presentation/platformAccountPresentation";
import { ModalErrorMessage, useModalErrorState } from "../ModalErrorMessage";
import {
  SingleSelectDropdown,
  type SingleSelectOption,
} from "../SingleSelectDropdown";
import { CodexQuotaMiniRows } from "./CodexQuotaMiniRows";
import {
  CodexContextOverrideEditor,
  resolveCodexContextOverridePreset,
} from "./CodexContextOverrideEditor";
import { CodexExperimentalModelEditor } from "./CodexExperimentalModelEditor";
import { getCodexExperimentalModelErrorMessage, resolveCodexLaunchModelSource } from "../../utils/codexExperimentalModel";
import { CodexSessionVisibilityRepairModal } from "./CodexSessionVisibilityRepairModal";
import { CodexSpeedControl } from "./CodexSpeedControl";
import { useLaunchPreviewChildReturnFocus } from "./useLaunchPreviewChildReturnFocus";
import "./CodexLaunchPreviewModal.css";

const PREVIEW_ICONS: Partial<Record<string, typeof Terminal>> = {
  provider: ArrowLeftRight, cli: Terminal, "local-cli": Terminal, "refresh-quota": RefreshCw,
  members: UserPlus, "api-service-membership": Server, "edit-credentials": Pencil,
  "service-panel": Database, "usage-detail": Database, dashboard: Database, tags: Tag,
  "account-note": FileText, export: Upload, "api-key-visibility": KeyRound, "oauth-binding": Link2,
  subscription: CalendarClock, "issue-detail": CircleAlert, "toggle-service": Power, "hide-entry": PanelTopClose,
  "full-page": ArrowRight, "clear-port": Wrench, "reset-credits": RefreshCw,
};
const PREVIEW_PRIORITY = ["provider", "members", "cli", "local-cli", "refresh-quota", "dashboard",
  "usage-detail", "service-panel", "api-service-membership", "edit-credentials", "account-note"];
const PREVIEW_MORE = ["reset-credits", "api-key-visibility", "toggle-service", "hide-entry", "clear-port", "oauth-binding"];

export const DEFAULT_CODEX_INSTANCE_ID = "__default__";

export interface CodexLaunchPreviewFact {
  label: string;
  value: string;
  monospace?: boolean;
  wide?: boolean;
  tone?: "warning" | "danger";
}

export interface CodexLaunchPreviewUsage {
  label: string;
  requests?: string | null;
  tokens?: string | null;
  cost?: string | null;
  extraLabel?: string | null;
  extraValue?: string | null;
}

export interface CodexLaunchPreviewSummary {
  badgeLabel?: string;
  contextText?: string;
  statusLabel?: string;
  statusTone?: "success" | "warning" | "neutral";
  facts?: CodexLaunchPreviewFact[];
  quotaItems?: UnifiedQuotaMetric[];
  usage?: CodexLaunchPreviewUsage | null;
  tags?: string[];
  footerText?: string;
}

export interface CodexLaunchPreviewAction {
  id: string;
  label: string;
  description: string;
  actionLabel?: string;
  control?: ReactNode;
  /** 行内左侧补充信息（如已选账号标签），与 DeepSeek 工具行保持同一布局。 */
  meta?: ReactNode;
  disabled?: boolean;
  tone?: "default" | "danger";
  onAction?: (launchOptions?: CodexLaunchPreviewLaunchOptions) => void | Promise<void>;
}

/** 启动预览里选好的启动配置，确认时交给调用方落盘。 */
export interface CodexLaunchPreviewLaunchOptions {
  modelRouting?: CodexInstanceModelRouting;
  saveAfterConfirmation?: () => Promise<boolean>;
  providerAccessMode?: DeepSeekAccessMode;
  imageGenerationAccountIds?: string[];
  imageGenerationAccountModels?: Record<string, string>;
}

/** 启动预览里的 OAuth 绑定状态（仅 API Key 账号展示）。 */
export interface CodexLaunchPreviewOAuthBinding {
  /** 已绑定的 OAuth 账号展示名；未绑定时为 null。 */
  boundAccountLabel?: string | null;
  /** 绑定的 OAuth 账号需要重新授权。 */
  needsReauth?: boolean;
  reauthDescription?: string | null;
}

interface CodexLaunchPreviewModalProps {
  remoteLabel?: string;
  localCliPreview?: boolean;
  launchBlockedReason?: string | null;
  serviceModelScope?: CodexServiceModelScope;
  account?: CodexAccount | null;
  accountLabel: string;
  accountMetaLabel?: string;
  oauthBinding?: CodexLaunchPreviewOAuthBinding | null;
  onBindOAuth?: () => void;
  onReauthorizeOAuth?: () => void;
  summary?: CodexLaunchPreviewSummary;
  actions?: CodexLaunchPreviewAction[];
  instanceId?: string;
  instanceLabel?: string;
  instanceOptions?: SingleSelectOption[];
  onInstanceChange?: (instanceId: string) => void | Promise<void>;
  mode?: "account" | "instance" | "apiService";
  onClose: () => void;
  onExecute: (
    launchAfterSwitch: boolean,
    launchOptions?: CodexLaunchPreviewLaunchOptions,
  ) => Promise<boolean | { projectStateDeferred: true }>;
}

interface ModelConfigSnapshot {
  mixedCatalog?: CodexRoutingCatalog;
  enabled: boolean;
  models: CodexExperimentalModelDefinition[];
  defaultModelId: string | null;
  routingRoutes: CodexInstanceApiRoute[];
}

interface ContextConfigSnapshot {
  enabled: boolean;
  contextWindowInput: string;
  compactLimitInput: string;
}

export function CodexLaunchPreviewModal({
  remoteLabel,
  localCliPreview = false,
  launchBlockedReason,
  account: accountSnapshot,
  serviceModelScope,
  accountLabel,
  accountMetaLabel,
  oauthBinding,
  onBindOAuth,
  onReauthorizeOAuth,
  summary,
  actions,
  instanceId = DEFAULT_CODEX_INSTANCE_ID,
  instanceLabel,
  instanceOptions,
  onInstanceChange,
  mode = "account",
  onClose,
  onExecute,
}: CodexLaunchPreviewModalProps) {
  const { t, i18n } = useTranslation();
  const [liveAccount, setLiveAccount] = useState<CodexAccount | null>(null);
  const cachedAccount = accountSnapshot && isCodexAccountDisplayCache(accountSnapshot) ? accountSnapshot : null;
  const account = cachedAccount && liveAccount?.id === cachedAccount.id ? liveAccount : accountSnapshot;
  const awaitingAccount = Boolean(account && isCodexAccountDisplayCache(account));
  const { status: accountReadStatus, start: loadAccount, reset: resetAccountRead, retry: retryAccountRead } = useAccountFormLoad();
  const { message: accountReadError, scrollKey: accountReadErrorScrollKey, set: setAccountReadError } = useModalErrorState();
  useEffect(() => {
    if (!cachedAccount || !awaitingAccount) {
      resetAccountRead();
      return;
    }
    loadAccount(() => readCodexAccountForEditing(cachedAccount), setLiveAccount, error => setAccountReadError(error ?
      t('messages.actionFailed', { action: t('codex.launchPreview.title'), error: String(error) }) : null));
  }, [awaitingAccount, cachedAccount, loadAccount, resetAccountRead, setAccountReadError, t]);
  const dialog = useRef<HTMLDivElement>(null);
  const accessModeDialog = useRef<HTMLDivElement>(null);
  const imageModeDialog = useRef<HTMLDivElement>(null);
  const refreshDialog = useRef<HTMLDivElement>(null);
  const modelDialog = useRef<HTMLDivElement>(null);
  const contextDialog = useRef<HTMLDivElement>(null);
  const [loadedConfig, setLoadedConfig] = useState<CodexQuickConfig | null>(
    null,
  );
  const { message: modelConfigError, scrollKey: modelErrorScrollKey, set: setModelConfigError } = useModalErrorState();
  const [catalogEnabled, setCatalogEnabled] = useState(false);
  const [models, setModels] = useState<CodexExperimentalModelDefinition[]>([]);
  const [defaultModelId, setDefaultModelId] = useState<string | null>(null);
  const [contextOverrideEnabled, setContextOverrideEnabled] = useState(false);
  const [contextWindowInput, setContextWindowInput] = useState("");
  const [compactLimitInput, setCompactLimitInput] = useState("");
  const { message: contextConfigError, scrollKey: contextErrorScrollKey, set: setContextConfigError } = useModalErrorState();
  const [contextConfigSaving, setContextConfigSaving] = useState(false);
  const [contextConfigReloading, setContextConfigReloading] = useState(false);
  const contextReloadRequest = useRef(0);
  const contextReloadPending = useRef(false);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [configLoadError, setConfigLoadError] = useState<string | null>(null);
  const [configReload, setConfigReload] = useState(0);
  const [loadedTarget, setLoadedTarget] = useState<string | null>(null);
  const [loadedInstanceKey, setLoadedInstanceKey] = useState<string | null>(null);
  const [checkingConfig, setCheckingConfig] = useState(false);
  const configSession = useRef(0);
  const configWritePending = useRef(false);
  const retainDraftOnReload = useRef(false);
  const [saving, setSaving] = useState(false);
  const [speedSaving, setSpeedSaving] = useState(false);
  const [changingInstance, setChangingInstance] = useState(false);
  const [runningActionId, setRunningActionId] = useState<string | null>(null);
  const [executing, setExecuting] = useState<"switch" | "launch" | null>(null);
  const [repairOpen, setRepairOpen] = useState(false);
  const [repairKind, setRepairKind] = useState<"visibility" | "history">("visibility");
  const [modelConfigOpen, setModelConfigOpen] = useState(false);
  const [contextConfigOpen, setContextConfigOpen] = useState(false);
  const [modelConfigSnapshot, setModelConfigSnapshot] =
    useState<ModelConfigSnapshot | null>(null);
  const [contextConfigSnapshot, setContextConfigSnapshot] =
    useState<ContextConfigSnapshot | null>(null);
  const [mixedCatalog, setMixedCatalog] = useState<CodexRoutingCatalog>();
  const [routingEnabled, setRoutingEnabled] = useState(false);
  const persistRoutingDisableRef = useRef(false);
  const [routingRoutes, setRoutingRoutes] = useState<CodexInstanceApiRoute[]>(
    [],
  );
  const [notice, setNotice] = useState<string | null>(null);
  const {
    message: error,
    scrollKey: errorScrollKey,
    set: setError,
  } = useModalErrorState();

  const {
    manualRefreshResult, forceRefreshing, manualRefreshedAccount,
    handleForceRefresh, closeManualRefreshResult, resetManualRefresh,
  } = useCodexManualRefresh(account, setNotice, setError);
  const initialImageGenerationAccountIds = useMemo(
    () =>
      (account?.api_image_generation_account_ids ?? []).filter(
        (value): value is string =>
          typeof value === "string" && value.trim().length > 0,
      ),
    [account?.api_image_generation_account_ids],
  );
  const [providerAccessMode, setProviderAccessMode] =
    useState<DeepSeekAccessMode | undefined>(() =>
      resolveCodexProviderAccessMode(account),
    );
  const [providerAccessModeDialogOpen, setProviderAccessModeDialogOpen] =
    useState(false);
  const [imageGenEnabled, setImageGenEnabled] = useState(
    () => initialImageGenerationAccountIds.length > 0,
  );
  const [imageGenAccountIds, setImageGenAccountIds] = useState<string[]>(
    () => initialImageGenerationAccountIds,
  );
  const [imageGenAccountModels, setImageGenAccountModels] = useState<Record<string, string>>(account?.api_image_generation_account_models ?? {});
  const [imageGenPickerOpen, setImageGenPickerOpen] = useState(false);
  const [imageGenModeSwitchOpen, setImageGenModeSwitchOpen] = useState(false);
  const childDialogOpen = repairOpen || modelConfigOpen || contextConfigOpen ||
    providerAccessModeDialogOpen || imageGenPickerOpen || imageGenModeSwitchOpen || Boolean(manualRefreshResult);
  useModalFocusTrap(dialog, true, true, !childDialogOpen);
  useModalFocusTrap(accessModeDialog, providerAccessModeDialogOpen);
  useModalFocusTrap(imageModeDialog, imageGenModeSwitchOpen);
  useModalFocusTrap(refreshDialog, Boolean(manualRefreshResult));
  useModalFocusTrap(modelDialog, modelConfigOpen);
  useModalFocusTrap(contextDialog, contextConfigOpen);
  const rememberChildTrigger = useLaunchPreviewChildReturnFocus(dialog, childDialogOpen);
  const accountId = account?.id ?? null;

  useEffect(() => {
    setProviderAccessMode(resolveCodexProviderAccessMode(account));
    setImageGenEnabled(initialImageGenerationAccountIds.length > 0);
    setImageGenAccountIds(initialImageGenerationAccountIds);
    setImageGenAccountModels(account?.api_image_generation_account_models ?? {});
    // 只在切换账号时重置草稿，避免账号列表刷新覆盖用户正在编辑的内容。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [accountId]);

  // 只有网关模式支持生图；切到直连 / CDP 时自动取消勾选并清空账号。
  const platformLaunch = useCodexPlatformLaunch(account, instanceId, mode === "instance", (ids, selectedModels) => {
    setImageGenEnabled(ids.length > 0);
    setImageGenAccountIds(ids);
    setImageGenAccountModels(selectedModels);
  });
  const isPlatform = !!platformLaunch;
  const deepSeekImageGenAvailable = isPlatform || providerAccessMode === DEEPSEEK_ACCESS_MODE_GATEWAY;
  useEffect(() => {
    if (
      !(account && isDeepSeekAccount(account)) ||
      deepSeekImageGenAvailable ||
      !imageGenEnabled
    ) {
      return;
    }
    setImageGenEnabled(false);
    setImageGenAccountIds([]);
  }, [account, deepSeekImageGenAvailable, imageGenEnabled]);

  const accounts = useCodexAccountStore((state) => state.accounts);
  const currentAccount = useCodexAccountStore((state) => state.currentAccount);
  const fetchAccounts = useCodexAccountStore((state) => state.fetchAccounts);
  const instances = useCodexInstanceStore((state) => state.instances);
  const selectedInstance = useMemo(
    () =>
      instances.find((item) => item.id === instanceId) ??
      (instanceId === DEFAULT_CODEX_INSTANCE_ID
        ? instances.find((item) => item.isDefault)
        : undefined),
    [instanceId, instances],
  );
  const previewTargetKey = JSON.stringify([instanceId, accountId]);
  const instanceConfigKey = codexLaunchPreviewInstanceConfigKey(selectedInstance);
  const instanceConfigChanged = loadedInstanceKey !== null && loadedInstanceKey !== instanceConfigKey;
  const configReady = loadedTarget === previewTargetKey && !loading &&
    (!configLoadError || configLoadError === "CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED") && loadedConfig !== null;
  const usesServiceCatalog = mode === "apiService" ||
    (mode === "instance" && selectedInstance?.bindAccountId === CODEX_API_SERVICE_BIND_ID);
  const [compaction, setCompaction] = useState<{ model: string; ids: string[] } | null>(null);
  const [compactionSaving, setCompactionSaving] = useState(false);
  useEffect(() => {
    setCompaction(null);
    if (!usesServiceCatalog) return;
    let active = true;
    void getCodexLocalAccessState().then(({ collection, modelIds }) => {
      if (active && collection?.gatewayMode === "native") {
        setCompaction({ model: collection.compactionModel ?? "", ids: modelIds });
      }
    }).catch((cause) => {
      if (active) setError(String(cause));
    });
    return () => { active = false; };
  }, [usesServiceCatalog, setError]);

  async function saveCompactionModel(model: string) {
    setCompactionSaving(true);
    setError(null);
    try {
      // Read the latest rules at save time, including edits made in the API service panel.
      const { collection } = await getCodexLocalAccessState();
      if (collection?.gatewayMode !== "native") {
        setCompaction(null);
        return;
      }
      const saved = await updateCodexLocalAccessModelRules(
        collection.modelAliases, collection.excludedModels, model,
      );
      setCompaction({ model: saved.collection?.compactionModel ?? "", ids: saved.modelIds });
      setNotice(t("codex.apiService.models.rulesSaved"));
    } catch (cause) {
      setError(String(cause));
    } finally {
      setCompactionSaving(false);
    }
  }
  const effectiveLaunchAccount = account ?? currentAccount;
  // A retained route must not project over an API Service or API key preview.
  const routingEnabledForSave = Boolean(
    routingEnabled && !usesServiceCatalog && effectiveLaunchAccount &&
    isStandardCodexOAuthAccount(effectiveLaunchAccount),
  );
  const picker = useMemo(() => projectRoutingCatalog(
    { models, defaultModelId }, mixedCatalog, routingRoutes, accounts, routingEnabledForSave,
  ), [models, defaultModelId, mixedCatalog, routingRoutes, accounts, routingEnabledForSave]);
  const resolveModelSource = useMemo(() => {
    return createCodexModelSourceResolver(
      normalizeCodexModelRoutingRoutes(routingRoutes, accounts),
      accounts,
      t,
      {
        routingEnabled: routingEnabledForSave,
        directAccount: account,
        serviceModelScope: usesServiceCatalog ? serviceModelScope ?? { accountIds: [] } : undefined,
      },
    );
  }, [account, accounts, routingEnabledForSave, routingRoutes, serviceModelScope, usesServiceCatalog, t]);
  const availableChannels = useMemo(() => {
    const providerAccounts = eligibleCodexModelRoutingAccounts(accounts);
    const discoveryFor = (provider: (typeof providerAccounts)[number] | undefined) => {
      const baseUrl = provider?.api_base_url?.trim();
      const apiKey = provider?.openai_api_key?.trim();
      return provider && baseUrl && apiKey ? {
        accountId: provider.id,
        baseUrl,
        apiKey,
        wireApi: provider.api_wire_api ?? undefined,
        authScheme: provider.api_auth_scheme ?? undefined,
      } : undefined;
    };
    if (!routingEnabledForSave) {
      if (!account || !isCodexApiKeyAccount(account)) return [];
      const discovery = discoveryFor(account);
      return discovery ? [{
        id: account.id,
        namespace: "",
        providerName: shortCodexRouteAccountLabel(account, account.email),
        models: account.api_model_catalog ?? [],
        discovery,
      }] : [];
    }
    return normalizeCodexModelRoutingRoutes(routingRoutes, accounts)
      .filter((route) => route.enabled)
      .map((route) => {
        const provider = providerAccounts.find(
          (acc) => acc.id === route.providerAccountId,
        );
        const upstreamModels = collectRouteUpstreamModels(route, provider);
        const name = shortCodexRouteAccountLabel(
          provider,
          provider?.email,
        );
        return {
          id: route.id,
          namespace: route.namespace,
          providerName: name,
          models: route.selectedModels ?? upstreamModels,
          discovery: discoveryFor(provider),
        };
      })
      .filter((group) => group.models.length > 0 || group.discovery);
  }, [account, accounts, routingRoutes, routingEnabledForSave]);
  const busy =
    compactionSaving ||
    speedSaving ||
    saving ||
    changingInstance ||
    runningActionId !== null ||
    forceRefreshing ||
    executing !== null;
  const configBusy = busy || (!isPlatform && (checkingConfig || contextConfigReloading || !configReady));
  const imageModelConfig = useCodexImageModelConfig(configBusy, imageGenPickerOpen || imageGenEnabled);
  const requestClose = useCallback(() => {
    // 只把本弹框自己的子弹框（codex-launch-preview-* 系列）视为“还叠着一层”：
    // 启动进度弹框、Windows 操作提示等全局弹框不是它的子级，不应该让「关闭」失效。
    const hasStackedModal = Array.from(
      document.querySelectorAll<HTMLElement>(".modal-overlay"),
    ).some((element) =>
      Array.from(element.classList).some(
        (className) =>
          className.startsWith("codex-launch-preview-") &&
          className !== "codex-launch-preview-overlay",
      ),
    );
    if (!hasStackedModal) {
      // Invalidate pending read-before-write work synchronously, before React
      // commits the unmount and runs passive-effect cleanup.
      configSession.current += 1;
      onClose();
    }
  }, [onClose]);
  useEscCloseTopmost(
    !busy &&
      !repairOpen &&
      !modelConfigOpen &&
      !contextConfigOpen &&
      !providerAccessModeDialogOpen &&
      !imageGenPickerOpen &&
      !imageGenModeSwitchOpen &&
      !manualRefreshResult,
    requestClose, dialog,
  );
  useEscCloseTopmost(providerAccessModeDialogOpen, () =>
    setProviderAccessModeDialogOpen(false), accessModeDialog,
  );
  useEscCloseTopmost(imageGenModeSwitchOpen, () => setImageGenModeSwitchOpen(false), imageModeDialog);

  const applyLoadedConfig = useCallback((config: CodexQuickConfig) => {
    setLoadedConfig(config);
    setCatalogEnabled(config.experimental_model_catalog_enabled);
    setModels(config.experimental_model_catalog_models);
    setDefaultModelId(
      config.experimental_model_catalog_default_model_id ?? null,
    );
    const contextWindow = config.detected_model_context_window;
    const compactLimit = config.detected_auto_compact_token_limit;
    setContextOverrideEnabled(
      contextWindow !== undefined || compactLimit !== undefined,
    );
    setContextWindowInput(contextWindow?.toString() ?? "");
    // 存量配置里压缩阈值缺失、等于或超过上下文时按 90% 归一，避免带出非法配对。
    setCompactLimitInput(resolveStoredCompactLimitInput(contextWindow, compactLimit));
    setModelsError(null);
  }, []);

  // Read the latest store values when a request completes, without subscribing
  // the read effect to every new instance object returned by status polling.
  const configLoadInputs = useRef({ selectedInstance, accounts, loadedConfig, loadedInstanceKey });
  configLoadInputs.current = { selectedInstance, accounts, loadedConfig, loadedInstanceKey };

  useEffect(() => {
    if (remoteLabel || isPlatform) { setLoading(false); setConfigLoadError(null); return; }
    let active = true;
    const session = ++configSession.current;
    contextReloadRequest.current += 1;
    contextReloadPending.current = false;
    setContextConfigReloading(false);
    configWritePending.current = false;
    setCheckingConfig(false);
    setLoading(true);
    setConfigLoadError(null);
    const previous = configLoadInputs.current;
    const retained = retainDraftOnReload.current && previous.loadedConfig
      ? { config: previous.loadedConfig, instanceKey: previous.loadedInstanceKey }
      : null;
    retainDraftOnReload.current = false;
    if (!retained) {
      setLoadedTarget(null);
      setLoadedInstanceKey(null);
    }
    setError(null);
    const cached = getCachedCodexLaunchPreviewConfig(instanceId, usesServiceCatalog, accountId);
    // A retry after a slow pre-save read keeps the user's draft. Only an
    // explicit reload after a conflict replaces it with the latest snapshot.
    if (!retained) {
      if (cached) {
        applyLoadedConfig(cached);
      } else {
        setLoadedConfig(null);
        setCatalogEnabled(false);
        setModels([]);
        setDefaultModelId(null);
        setContextOverrideEnabled(false);
        setContextWindowInput("");
        setCompactLimitInput("");
      }
      setModelsError(null);
    }
    setNotice(null);
    resetManualRefresh();
    persistRoutingDisableRef.current = false;
    const { selectedInstance: initialInstance, accounts: initialAccounts } = configLoadInputs.current;
    const routing = initialInstance?.modelRouting;
    const loadedRoutes = normalizeCodexModelRoutingRoutes(
      routing?.routes ?? [],
      initialAccounts,
    );
    if (!retained) {
      setRoutingEnabled(Boolean(routing?.enabled));
      setRoutingRoutes(loadedRoutes);
      setMixedCatalog(routing?.catalog);
    }
    const startedAt = performance.now();
    void loadCodexLaunchPreviewConfig(instanceId, usesServiceCatalog, accountId)
      .then((config) => {
        if (active && session === configSession.current) {
          const latest = configLoadInputs.current;
          const latestRouting = latest.selectedInstance?.modelRouting;
          const latestRoutes = normalizeCodexModelRoutingRoutes(latestRouting?.routes ?? [], latest.accounts);
          if (retained) {
            if (codexLaunchPreviewQuickConfigKey(config) !== codexLaunchPreviewQuickConfigKey(retained.config) ||
                (retained.instanceKey !== null && retained.instanceKey !== codexLaunchPreviewInstanceConfigKey(latest.selectedInstance))) {
              setConfigLoadError("CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED");
            }
            return;
          }
          applyLoadedConfig(config);
          setLoadedTarget(previewTargetKey);
          setLoadedInstanceKey(latest.selectedInstance ? codexLaunchPreviewInstanceConfigKey(latest.selectedInstance) : null);
          setRoutingEnabled(Boolean(latestRouting?.enabled));
          setRoutingRoutes(latestRoutes);
          setMixedCatalog(latestRouting?.catalog);
        }
      })
      .catch((loadError) => {
        if (!active || session !== configSession.current) return;
        setConfigLoadError(String(loadError).replace(/^Error:\s*/, ""));
      })
      .finally(() => {
        console.info("[Codex Launch Preview] config read finished", {
          instanceId, elapsedMs: Math.round(performance.now() - startedAt), active,
        });
        if (active && session === configSession.current) setLoading(false);
      });
    return () => {
      active = false;
      configSession.current += 1;
    };
  }, [previewTargetKey, accountId, usesServiceCatalog, configReload, applyLoadedConfig, instanceId, setError, isPlatform, remoteLabel, resetManualRefresh]);

  // An initially empty instance cache can arrive after the configuration read.
  // Initialize routing once; later runtime-only refreshes never replace drafts.
  useEffect(() => {
    if (loading || loadedTarget !== previewTargetKey || loadedInstanceKey !== null || !selectedInstance) return;
    const routing = selectedInstance.modelRouting;
    const routes = normalizeCodexModelRoutingRoutes(routing?.routes ?? [], accounts);
    setRoutingEnabled(Boolean(routing?.enabled));
    setRoutingRoutes(routes);
    setMixedCatalog(routing?.catalog);
    setLoadedInstanceKey(instanceConfigKey);
  }, [accounts, instanceConfigKey, loadedInstanceKey, loadedTarget, loading, previewTargetKey, selectedInstance]);

  const configErrorMessage = configLoadError === "CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED"
    ? t("codex.launchPreview.configChanged")
    : configLoadError === "CODEX_PREVIEW_ACCOUNT_MISSING"
      ? t("instances.quota.accountMissing")
      : configLoadError === CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT
        ? t("codex.launchPreview.configLoadTimeout")
        : configLoadError
          ? t("instances.form.codexQuickConfig.loadFailed", { error: configLoadError })
          : null;

  const normalizedRoutingRoutes = useMemo(
    () => normalizeCodexModelRoutingRoutes(routingRoutes, accounts),
    [accounts, routingRoutes],
  );
  // 后端保存路由配置时校验的是「目标实例当前生效的绑定账号」，不是正在预览的账号，
  // 所以必须按实例当前绑定判断是否需要一并下发路由底座账号（与实例表单行为一致）。
  const instanceEffectiveBindAccountId = useMemo(
    () =>
      resolveInstanceEffectiveBindAccountId({
        isDefaultInstance: instanceId === DEFAULT_CODEX_INSTANCE_ID,
        followLocalAccount: Boolean(selectedInstance?.followLocalAccount),
        bindAccountId: selectedInstance?.bindAccountId ?? null,
        localCurrentAccountId: currentAccount?.id ?? null,
      }),
    [currentAccount?.id, instanceId, selectedInstance],
  );
  const mixedRoutingOAuthAccount = useMemo(() => {
    if (!routingEnabledForSave) return null;
    return resolveLaunchPreviewRoutingBaseAccount(
      accounts,
      effectiveLaunchAccount,
      instanceEffectiveBindAccountId,
    );
  }, [
    accounts,
    effectiveLaunchAccount,
    instanceEffectiveBindAccountId,
    routingEnabledForSave,
  ]);
  const mixedRoutingBindAccountId = resolveLaunchPreviewRoutingBindAccountId({
    routingEnabled: routingEnabledForSave,
    routingBaseAccountId: mixedRoutingOAuthAccount?.id ?? null,
    instanceEffectiveBindAccountId,
  });
  const contextOverridePreset = resolveCodexContextOverridePreset(
    contextOverrideEnabled,
    contextWindowInput,
    compactLimitInput,
  );

  const nextModelRouting = useMemo(
    () =>
      buildCodexModelRoutingValue(
        routingEnabledForSave,
        normalizedRoutingRoutes,
        mixedCatalog,
      ),
    [normalizedRoutingRoutes, routingEnabledForSave, mixedCatalog],
  );
  // 比较表单中的开关与渠道。换账号产生的绑定变化和自动关闭路由，
  // 由后端随凭据提交，预览、切换实例和保存其他字段都不提前写入。
  const routingDirty = useMemo(() => {
    const current = selectedInstance?.modelRouting;
    return !areCodexModelRoutingsEqual(
      buildCodexModelRoutingValue(
        Boolean(current?.enabled),
        normalizeCodexModelRoutingRoutes(current?.routes ?? [], accounts),
        current?.catalog,
      ),
      buildCodexModelRoutingValue(routingEnabled, normalizedRoutingRoutes, mixedCatalog),
    );
  }, [accounts, normalizedRoutingRoutes, routingEnabled, selectedInstance?.modelRouting, mixedCatalog]);
  const quickConfigDirty = useMemo(() => {
    if (!loadedConfig) return false;
    const contextDirty =
      contextOverrideEnabled !==
        (loadedConfig.detected_model_context_window !== undefined ||
          loadedConfig.detected_auto_compact_token_limit !== undefined) ||
      (contextOverrideEnabled &&
        (contextWindowInput !==
          (loadedConfig.detected_model_context_window?.toString() ?? "") ||
          compactLimitInput !==
            (loadedConfig.detected_auto_compact_token_limit?.toString() ?? "")));
    return (
      contextDirty ||
      loadedConfig.experimental_model_catalog_enabled !== catalogEnabled ||
      JSON.stringify(loadedConfig.experimental_model_catalog_models) !== JSON.stringify(models) ||
      (loadedConfig.experimental_model_catalog_default_model_id ?? null) !== defaultModelId
    );
  }, [
    catalogEnabled,
    compactLimitInput,
    contextOverrideEnabled,
    contextWindowInput,
    defaultModelId,
    loadedConfig,
    models,
  ]);
  const dirty = quickConfigDirty || routingDirty;

  const persistDraft = useCallback(async (
    action: "save" | "launch" | "changeInstance" = "save",
    modelSave?: { enabled: boolean; reportError: (message: string | null) => void },
  ) => {
    if (configBusy || configWritePending.current || !loadedConfig) return false;
    const preferCurrentConfig = action === "launch";
    // Only an explicit route save may change the account before a switch.
    // Return the draft to this attempt only after checking for stale configuration.
    const stagedRouting = mode === "account" && routingDirty && mixedRoutingBindAccountId &&
      (action !== "save" || modelSave) ? nextModelRouting : undefined;
    if (action === "changeInstance" && stagedRouting && !quickConfigDirty) return true;
    if (!modelSave && !dirty && !instanceConfigChanged && configLoadError !== "CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED") return true;
    const enabled = modelSave?.enabled ?? catalogEnabled;
    const reportError = modelSave?.reportError ?? setError;
    const session = configSession.current;
    configWritePending.current = true;
    setCheckingConfig(true);
    setNotice(null);
    reportError(null);
    try {
      // Check before a write, not during passive status refresh. Closing the
      // dialog while this read is pending invalidates the session and cancels
      // the write; merely abandoning the Promise would still apply it later.
      const latest = await loadCodexLaunchPreviewConfig(instanceId, usesServiceCatalog, accountId);
      if (session !== configSession.current) return false;
      const currentInstance = configLoadInputs.current.selectedInstance;
      if (codexLaunchPreviewQuickConfigKey(latest) !== codexLaunchPreviewQuickConfigKey(loadedConfig) ||
          (loadedInstanceKey !== null && loadedInstanceKey !== codexLaunchPreviewInstanceConfigKey(currentInstance)) ||
          configLoadError === "CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED") {
        if (!preferCurrentConfig) {
          setConfigLoadError("CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED");
          modelSave?.reportError(t("codex.launchPreview.configChanged"));
          return false;
        }
        // 启动/切号以当前配置为准：放弃过期草稿，不回写旧配置，也不要求手动重载。
        rememberCodexLaunchPreviewConfig(instanceId, latest, usesServiceCatalog, accountId);
        applyLoadedConfig(latest);
        setLoadedInstanceKey(currentInstance ? codexLaunchPreviewInstanceConfigKey(currentInstance) : null);
        const routes = normalizeCodexModelRoutingRoutes(currentInstance?.modelRouting?.routes ?? [], accounts);
        setRoutingEnabled(Boolean(currentInstance?.modelRouting?.enabled));
        setRoutingRoutes(routes);
        setMixedCatalog(currentInstance?.modelRouting?.catalog);
        setConfigLoadError(null);
        return true;
      }
      if (enabled && modelsError && models.length > 0 && !routingEnabledForSave) {
        reportError(modelsError);
        return false;
      }
      const contextWindow = Number.parseInt(contextWindowInput, 10);
      const compactLimit = compactLimitInput.trim()
        ? Number.parseInt(compactLimitInput, 10)
        : undefined;
      if (
        !modelSave && contextOverrideEnabled &&
        (!Number.isSafeInteger(contextWindow) || contextWindow <= 0)
      ) {
        reportError(t("codex.experimentalModelCatalog.models.validation.contextWindow"));
        return false;
      }
      if (
        !modelSave && contextOverrideEnabled &&
        compactLimit !== undefined &&
        (!Number.isSafeInteger(compactLimit) || compactLimit <= 0)
      ) {
        reportError(t("codex.experimentalModelCatalog.models.validation.autoCompact"));
        return false;
      }
      if (
        !modelSave && contextOverrideEnabled &&
        compactLimit !== undefined &&
        compactLimit >= contextWindow
      ) {
        reportError(t("codex.experimentalModelCatalog.models.validation.autoCompactRange"));
        return false;
      }
      // 只有本次保存/启动仍然启用路由时才校验路由底座；
      // 目标是普通账号（API Key / API 服务）时路由会在保存时自动关闭，不能再拦住启动。
      if (routingEnabledForSave) {
        // 与实例表单一致：没有可直接登录的 OAuth 订阅账号时直接给出可读提示，
        // 不要等后端用实例旧绑定校验失败后再抛出难懂的报错。
        if (!mixedRoutingOAuthAccount) {
          reportError(
            t("instances.form.modelRouting.oauthRequired"),
          );
          return false;
        }
        if (routingRoutes.length === 0) {
          reportError(
            t("instances.form.modelRouting.routeRequired"),
          );
          return false;
        }
        const providerAccounts = eligibleCodexModelRoutingAccounts(accounts);
        for (const route of normalizedRoutingRoutes) {
          const namespace = route.namespace.trim().toLowerCase();
          if (
            !/^[a-z0-9][a-z0-9_-]{1,31}$/.test(namespace) ||
            ["official", "subscription", "openai", "codex", "oauth"].includes(
              namespace,
            )
          ) {
            reportError(
              t("instances.form.modelRouting.invalidNamespace"),
            );
            return false;
          }
          if (
            !providerAccounts.some(
              (account) => account.id === route.providerAccountId,
            )
          ) {
            reportError(
              t("instances.form.modelRouting.providerRequired"),
            );
            return false;
          }
        }
      }
      const routeOnly = !quickConfigDirty && enabled === loadedConfig.experimental_model_catalog_enabled;
      if (stagedRouting && routeOnly) return stagedRouting;
      setCheckingConfig(false);
      setSaving(true);
      // The editable mixed view travels with the routes, never in the shared
      // profile catalog (including a deferred save for the next launch).
      const nextCatalog = resolveRoutingCatalog(models, enabled, defaultModelId);
      let saved: CodexQuickConfig;
      if (routingDirty && !stagedRouting) {
        const routeUpdate = {
          instanceId,
          bindAccountId: mixedRoutingBindAccountId,
          modelRouting: nextModelRouting,
          deferBindAccountApplication: true,
        };
        const result = routeOnly
          ? { instance: await updateCodexInstance(routeUpdate), quickConfig: latest }
          : await saveCodexInstanceConfiguration({
              ...routeUpdate,
              updateContextOverride: !modelSave,
              modelContextWindow: contextOverrideEnabled ? contextWindow : null,
              autoCompactTokenLimit: contextOverrideEnabled ? (compactLimit ?? null) : null,
              experimentalModelCatalogEnabled: nextCatalog.enabled,
              experimentalModelCatalogModels: nextCatalog.models,
              experimentalModelCatalogDefaultModelId: nextCatalog.defaultModelId,
            });
        saved = result.quickConfig;
        if (session === configSession.current) {
          setLoadedInstanceKey(codexLaunchPreviewInstanceConfigKey(result.instance));
        }
        useCodexInstanceStore.setState({
          instances: useCodexInstanceStore.getState().instances.map((item) =>
            item.id === result.instance.id ? result.instance : item),
        });
      } else if (modelSave) {
        saved = await saveCodexInstanceModelCatalog(
          instanceId, nextCatalog.enabled, nextCatalog.models, nextCatalog.defaultModelId,
        );
      } else {
        saved = await saveCodexInstanceQuickConfig(
          instanceId,
          contextOverrideEnabled ? contextWindow : undefined,
          contextOverrideEnabled ? compactLimit : undefined,
          nextCatalog.enabled,
          nextCatalog.models,
          nextCatalog.defaultModelId,
        );
      }
      if (latest.experimental_model_catalog_reset_models) {
        saved = {
          ...saved,
          experimental_model_catalog_reset_models: latest.experimental_model_catalog_reset_models,
          experimental_model_catalog_reset_default_model_id: latest.experimental_model_catalog_reset_default_model_id,
        };
      }
      saved = { ...saved, preview_account_catalog_modes: latest.preview_account_catalog_modes };
      rememberCodexLaunchPreviewConfig(instanceId, saved, usesServiceCatalog, accountId);
      // A dispatched write may finish after Close. Keep shared snapshots current,
      // but do not revive the dismissed preview or continue its launch/switch.
      if (session !== configSession.current) return false;
      applyLoadedConfig(saved);
      setRoutingRoutes(normalizedRoutingRoutes);
      setNotice(routingDirty && !stagedRouting
        ? t("instances.form.modelRouting.savedForNextLaunch", "已保存，下次通过 Cockpit 启动 Codex 时生效；当前会话保持不变。")
        :
        t(
          "codex.modelProviders.quickConfig.saveSuccess",
          "当前 Codex 配置已保存",
        ),
      );
      return stagedRouting ?? true;
    } catch (saveError) {
      if (session !== configSession.current) return false;
      if (String(saveError).replace(/^Error:\s*/, "") === CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT) {
        setConfigLoadError(CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT);
        modelSave?.reportError(t("codex.launchPreview.configLoadTimeout"));
        return false;
      }
      reportError(
        getCodexExperimentalModelErrorMessage(t, saveError) ??
          t("quickSettings.codex.quickConfig.saveFailed", {
            error: String(saveError).replace(/^Error:\s*/, ""),
          }),
      );
      return false;
    } finally {
      if (session === configSession.current) {
        configWritePending.current = false;
        setCheckingConfig(false);
        setSaving(false);
      }
    }
  }, [
    accounts,
    applyLoadedConfig,
    catalogEnabled,
    configBusy,
    compactLimitInput,
    contextOverrideEnabled,
    contextWindowInput,
    defaultModelId,
    dirty,
    quickConfigDirty,
    accountId,
    usesServiceCatalog,
    instanceConfigChanged,
    configLoadError,
    loadedConfig,
    loadedInstanceKey,
    models,
    modelsError,
    instanceId,
    mode,
    nextModelRouting,
    routingDirty,
    routingEnabledForSave,
    mixedRoutingBindAccountId,
    mixedRoutingOAuthAccount,
    normalizedRoutingRoutes,
    setError,
    t,
  ]);

  useEffect(() => {
    if (!persistRoutingDisableRef.current || routingEnabled) return;
    persistRoutingDisableRef.current = false;
    void persistDraft();
  }, [persistDraft, routingEnabled]);

  const handleExecute = useCallback(
    async (launchAfterSwitch: boolean, cliAction?: CodexLaunchPreviewAction) => {
      if (remoteLabel) {
        if (busy || launchBlockedReason) return;
        setExecuting("switch");
        setError(null);
        try {
          await onExecute(false);
        } catch (cause) {
          setError(String(cause).replace(/^Error:\s*/, ""));
        } finally {
          setExecuting(null);
        }
        return;
      }
      if (configBusy) return;
      if (platformLaunch) {
        setError(null);
        setExecuting(launchAfterSwitch ? "launch" : "switch");
        try {
          await platformLaunch.execute(launchAfterSwitch, cliAction?.id === "cli" || (mode === "instance" && platformLaunch.instanceCli),
            imageGenEnabled ? imageGenAccountIds : [], imageGenEnabled ? imageGenAccountModels : {});
          if (mode === "instance") await onExecute(false);
          else onClose();
        } catch (cause) {
          setError(formatAcpCodexError(t, cause));
        } finally { setExecuting(null); }
        return;
      }
      if (account && isDeepSeekAccount(account) && imageGenEnabled && !imageModelConfig.loaded && imageGenAccountIds.length > 0) {
        setError(t("codex.localAccess.imageAccounts.loadFailed"));
        setImageGenPickerOpen(true);
        return;
      }
      if (account && isDeepSeekAccount(account) && imageGenEnabled && imageModelConfig.loaded &&
          eligibleImageAccountIds(imageGenAccountIds, accounts, imageModelConfig.model, imageModelConfig.deletedModels).some((id) => {
            const item = accounts.find((candidate) => candidate.id === id)!;
            return isCodexApiKeyAccount(item) && !resolveImageAccountModel(item, imageModelConfig.model, imageGenAccountModels, imageModelConfig.deletedModels);
          })) {
        setError(t("codex.localAccess.imageAccounts.modelRequired"));
        setImageGenPickerOpen(true);
        return;
      }
      const session = configSession.current;
      // API 服务尚未启用时，确认前不能写入实例草稿（包括自动关闭旧混合路由）。
      let stagedRouting: CodexInstanceModelRouting | undefined;
      const saveAfterConfirmation = async () => {
        if (session !== configSession.current) return false;
        const saved = await persistDraft("launch");
        if (typeof saved === "object") stagedRouting = saved;
        return Boolean(saved) && session === configSession.current;
      };
      if ((mode !== "apiService" || cliAction?.onAction) && !(await saveAfterConfirmation())) return;
      setExecuting(launchAfterSwitch ? "launch" : "switch");
      setNotice(null);
      setError(null);
      try {
        const launchOptions: CodexLaunchPreviewLaunchOptions | undefined =
          account && isDeepSeekAccount(account)
            ? {
                providerAccessMode,
                imageGenerationAccountIds: imageGenEnabled
                  ? configuredImageAccountIds(imageGenAccountIds, accounts, imageModelConfig.model, imageGenAccountModels, imageModelConfig.deletedModels)
                  : [],
                imageGenerationAccountModels: imageGenEnabled
                  ? selectedImageAccountModels(imageGenAccountIds, accounts, imageModelConfig.model, imageGenAccountModels, imageModelConfig.deletedModels)
                  : {},
              }
            : account && isCodexApiKeyAccount(account) && providerAccessMode
              ? { providerAccessMode }
              : stagedRouting ? { modelRouting: stagedRouting } : undefined;
        if (cliAction?.onAction) {
          // CLI 入口复用配置校验与保存，随后直接进入 CLI 弹框。
          await cliAction.onAction(launchOptions ?? {});
          onClose();
        } else {
          const result = await onExecute(
            launchAfterSwitch,
            mode === "apiService" ? { saveAfterConfirmation } : launchOptions,
          );
          if (typeof result === "object" && result.projectStateDeferred) {
            setError(t("codex.sessionManager.repairModal.switchProjectsDeferred"));
          }
        }
      } catch (executeError) {
        if (isCodexLaunchCancelled(executeError)) return;
        const message = String(executeError).replace(/^Error:\s*/, "");
        setError(message.startsWith("codex.localAccess.") ? t(message) : message);
      } finally {
        // 启动事务超时或长期不返回时，按钮不能永久停在“加载中”状态。
        setExecuting(null);
      }
    },
    [
      accounts,
      remoteLabel, busy, launchBlockedReason,
      platformLaunch,
      mode,
      configBusy,
      providerAccessMode,
      imageGenAccountIds,
      imageGenAccountModels,
      imageModelConfig.model,
      imageModelConfig.loaded,
      imageModelConfig.deletedModels,
      account,
      t,
      imageGenEnabled,
      onClose,
      onExecute,
      persistDraft,
      setError,
    ],
  );

  const unavailable =
    loadedConfig &&
    !loadedConfig.experimental_model_catalog_available &&
    !loadedConfig.experimental_model_catalog_enabled;
  const previewSource = resolveCodexLaunchModelSource(
    loadedConfig, providerAccessMode, catalogEnabled, usesServiceCatalog, routingEnabledForSave,
  );
  const showInstanceModels = previewSource === "instance" || previewSource === "service" ||
    previewSource === "routing";
  const previewSourceDescription = previewSource === "account"
    ? t("codex.modelManagement.previewAccount")
    : previewSource === "service"
      ? t("codex.modelManagement.previewService")
      : previewSource === "instance"
        ? t("codex.modelManagement.previewInstance")
        : previewSource === "native"
          ? t("codex.modelManagement.previewNative")
          : previewSource === "routing" ? t("codex.modelManagement.routingManagedHint") : t("common.loading");
  const defaultModel = picker.defaultModelId
    ? picker.models.find((model) => model.model_id === picker.defaultModelId)
    : null;
  const defaultModelLabel =
    defaultModel?.display_name ||
    defaultModel?.model_id ||
    t("codex.experimentalModelCatalog.models.followOfficial", "跟随官方");

  const isApiKeySubject = Boolean(account && isCodexApiKeyAccount(account));
  // DeepSeek 走自己的模型目录与 API Key 鉴权：不显示 Token 刷新与官方模型管理。
  const isDeepSeekSubject = Boolean(account && isDeepSeekAccount(account));
  /** API 服务固定走网关模式，接入方式只读展示。 */
  const providerRowsVisible = isPlatform || isDeepSeekSubject || mode === "apiService";
  const providerAccessModeReadOnly = mode === "apiService";
  const providerAccessModes = account && isApiKeySubject ? codexProviderAccessModes(account) : [];
  const imageGenAvailable = deepSeekImageGenAvailable;

  const accountPresentation = useMemo(
    () => (account ? buildCodexAccountPresentation(account, t) : null),
    [account, t],
  );
  const accountAuthMetadata = useMemo(
    () => (account && !isApiKeySubject ? getCodexAuthMetadata(account) : null),
    [account, isApiKeySubject],
  );
  const accountSubscription = useMemo(
    () =>
      account && !isApiKeySubject
        ? getCodexSubscriptionPresentationForAccount(account, t)
        : null,
    [account, isApiKeySubject, t],
  );
  const fallbackContextText = useMemo(() => {
    if (!account) return "";
    if (isApiKeySubject) {
      return (
        account.api_provider_name?.trim() ||
        account.api_base_url?.trim() ||
        account.auth_mode?.trim() ||
        "API Key"
      );
    }
    const organizationId = account.organization_id?.trim();
    const workspace =
      accountAuthMetadata?.workspaces.find(
        (item) => organizationId && item.id === organizationId,
      ) ||
      accountAuthMetadata?.workspaces.find((item) => item.is_default) ||
      accountAuthMetadata?.workspaces[0];
    const loginProvider = formatCodexLoginProvider(
      accountAuthMetadata?.authProvider,
    );
    return (
      account.account_name?.trim() ||
      workspace?.title?.trim() ||
      loginProvider ||
      account.auth_mode?.trim() ||
      "Codex"
    );
  }, [account, accountAuthMetadata, isApiKeySubject]);
  const fallbackFacts = useMemo<CodexLaunchPreviewFact[]>(() => {
    if (!account) return [];
    if (isApiKeySubject) {
      const modelCount = account.api_model_catalog?.length ?? 0;
      return [
        {
          label: t("codex.api.provider.label", "供应商"),
          value:
            account.api_provider_name?.trim() ||
            account.api_provider_id?.trim() ||
            t("codex.api.provider.custom", "自定义"),
        },
        {
          label: t("codex.api.baseUrl", "Base URL"),
          value: account.api_base_url?.trim() || "-",
          monospace: true,
          wide: true,
        },
        {
          label: t("codex.api.modelCatalog.label", "模型列表"),
          value:
            modelCount > 0
              ? t("codex.api.modelCatalog.count", {
                  count: modelCount,
                  defaultValue: "{{count}} 个模型",
                })
              : t("common.none", "暂无"),
        },
      ];
    }
    return [
      {
        label: t("kiro.account.userId", "用户 ID"),
        value:
          accountAuthMetadata?.userId?.trim() ||
          account.user_id?.trim() ||
          t("common.none", "暂无"),
        monospace: true,
      },
      {
        label: t("codex.apiSwitchNotice.type.account", "账号"),
        value:
          accountAuthMetadata?.chatgptAccountId?.trim() ||
          account.account_id?.trim() ||
          t("common.none", "暂无"),
        monospace: true,
      },
      {
        label: t("codex.subscription.label", "有效期"),
        value: accountSubscription
          ? `${accountSubscription.valueText}${
              accountSubscription.detailText
                ? ` · ${accountSubscription.detailText}`
                : ""
            }`
          : t("common.none", "暂无"),
      },
    ];
  }, [account, accountAuthMetadata, accountSubscription, isApiKeySubject, t]);
  const tokenExpiryFacts = useMemo<CodexLaunchPreviewFact[]>(() => {
    const tokenAccount = manualRefreshedAccount ?? account;
    if (!tokenAccount || !isStandardCodexOAuthAccount(tokenAccount)) return [];

    const nowSeconds = Math.floor(Date.now() / 1000);
    const locale = i18n.resolvedLanguage || i18n.language;
    const relativeTime = new Intl.RelativeTimeFormat(locale, {
      numeric: "auto",
    });
    const formatExpiry = (expiresAt: number | null) => {
      if (expiresAt === null) {
        return t("codex.switchProgress.detail.expiryUnknown");
      }
      const diffSeconds = expiresAt - nowSeconds;
      const absoluteSeconds = Math.abs(diffSeconds);
      let unit: Intl.RelativeTimeFormatUnit = "minute";
      let divisor = 60;
      if (absoluteSeconds >= 36 * 60 * 60) {
        unit = "day";
        divisor = 24 * 60 * 60;
      } else if (absoluteSeconds >= 90 * 60) {
        unit = "hour";
        divisor = 60 * 60;
      }
      const relativeValue =
        diffSeconds < 0
          ? Math.floor(diffSeconds / divisor)
          : Math.max(1, Math.ceil(diffSeconds / divisor));
      return t("codex.switchProgress.detail.expiresAt", {
        time: new Date(expiresAt * 1000).toLocaleString(locale),
        relative: relativeTime.format(relativeValue, unit),
      });
    };
    const buildFact = (
      label: string,
      token: string | undefined,
      refreshLeadSeconds: number,
      affectsAuthorization = true,
    ): CodexLaunchPreviewFact => {
      const expiresAt = getCodexJwtExpiration(token?.trim() || "");
      return {
        label,
        value: formatExpiry(expiresAt),
        tone:
          !affectsAuthorization
            ? undefined
            : expiresAt !== null && expiresAt <= nowSeconds
              ? "danger"
              : expiresAt !== null && expiresAt <= nowSeconds + refreshLeadSeconds
                ? "warning"
                : undefined,
      };
    };

    return [
      buildFact("access_token", tokenAccount.tokens?.access_token, 5 * 60),
      buildFact("id_token", tokenAccount.tokens?.id_token, 10 * 60, false),
    ];
  }, [account, i18n.language, i18n.resolvedLanguage, manualRefreshedAccount, t]);
  const accountFacts = summary?.facts ?? fallbackFacts;
  const displayQuotaItems =
    summary?.quotaItems ?? accountPresentation?.quotaItems.slice(0, 3) ?? [];
  const displayActions: CodexLaunchPreviewAction[] = remoteLabel
    ? (actions ?? []).map(item => item.id === "cli" ? {
        ...item,
        // This opens the explicit local CLI preview. It must not be routed
        // through handleExecute, which switches the selected SSH host.
        id: "local-cli",
        label: [t("remoteEnv.localShort"), item.label].join(" · "),
        description: t("remoteEnv.localSub"),
        disabled: item.disabled || Boolean(launchBlockedReason),
      } : item)
    : platformLaunch ? [
    ...(actions ?? []).filter(a => ["original", "tags", "account-note", "api-service-membership"].includes(a.id)),
    ...(mode === "instance" ? [] : [{ id: "cli", label: t("common.cliQuickLaunch"), description: t("codex.acpLaunch.terminalHint"), onAction: () => {} }]),
    { id: "refresh-quota", label: t("common.shared.refreshQuota"), description: platformLaunch.name, onAction: platformLaunch.refresh },
  ] : actions ?? [];
  const displayBadgeLabel =
    summary?.badgeLabel ||
    accountMetaLabel ||
    accountPresentation?.planLabel ||
    (mode === "apiService" ? "API Key" : "Codex");
  const displayContextText = [
    platformLaunch?.name || summary?.contextText || fallbackContextText,
    summary?.footerText,
  ].filter(Boolean).join(" · ");
  // API 服务的「启用生图」：在预览正文里单独成行，与 DeepSeek 启动预览保持一致。
  const imageForwardAction = displayActions.find(
    (action) => action.id === "image-forward",
  );
  const footerToolActions = displayActions.filter(
    (action) =>
      action.id !== "delete" &&
      action.id !== "speed" &&
      action.id !== "image-forward",
  );
  const subject = account ? acpSource(account)?.platform ?? (isApiKeySubject ? "api" : "oauth") : "service";
  const previewScope = `codex.preview.${subject}.${mode}${remoteLabel ? ".remote" : ""}`;
  const subjectIcon =
    mode === "apiService" ? (
      <Server size={19} />
    ) : isApiKeySubject ? (
      <KeyRound size={19} />
    ) : (
      <UserRound size={19} />
    );

  const openModelConfig = useCallback(async () => {
    if (configBusy || unavailable) return;
    const session = configSession.current;
    // Per-model edits require the catalog persistence policy. Ask explicitly even
    // with mixed routing enabled, otherwise the backend discards the draft.
    if (!catalogEnabled) {
      const confirmed = await confirmDialog(
        t("codex.modelManagement.enableConfirmDescription"),
        {
          title: t("codex.modelManagement.enableConfirmTitle", "开启模型管理？"),
          okLabel: t("codex.modelManagement.enableConfirmAction", "开启并配置"),
          cancelLabel: t("common.cancel", "取消"),
          kind: "warning",
        },
      );
      if (!confirmed || session !== configSession.current) return;
    }
    setModelConfigSnapshot({
      enabled: catalogEnabled,
      mixedCatalog,
      models: models.map((model) => ({
        ...model,
        reasoning_efforts: model.reasoning_efforts
          ? [...model.reasoning_efforts]
          : undefined,
      })),
      defaultModelId,
      routingRoutes: routingRoutes.map((route) => ({
        ...route,
        selectedModels: route.selectedModels?.slice(),
        extraModels: route.extraModels?.slice(),
      })),
    });
    setCatalogEnabled(true);
    setNotice(null);
    setError(null);
    setModelConfigError(null);
    setModelConfigOpen(true);
  }, [
    configBusy,
    catalogEnabled,
    defaultModelId,
    models,
    mixedCatalog,
    routingRoutes,
    setError,
    setModelConfigError,
    t,
    unavailable,
  ]);

  const handleInstanceChange = useCallback(
    async (nextInstanceId: string) => {
      if (
        busy || checkingConfig ||
        (!configReady && loadedTarget === previewTargetKey && dirty) ||
        !onInstanceChange ||
        !nextInstanceId ||
        nextInstanceId === instanceId
      ) {
        return;
      }
      const session = configSession.current;
      if (configReady) {
        const saved = await persistDraft("changeInstance");
        if (!saved || session !== configSession.current) return;
      }
      setChangingInstance(true);
      setNotice(null);
      setError(null);
      try {
        await onInstanceChange(nextInstanceId);
      } catch (changeError) {
        setError(String(changeError).replace(/^Error:\s*/, ""));
      } finally {
        setChangingInstance(false);
      }
    },
    [busy, checkingConfig, configReady, dirty, instanceId, loadedTarget, onInstanceChange, persistDraft, previewTargetKey, setError],
  );

  const closeModelConfig = useCallback(
    (saved: boolean) => {
      if (!saved && modelConfigSnapshot) {
        setCatalogEnabled(modelConfigSnapshot.enabled);
        setMixedCatalog(modelConfigSnapshot.mixedCatalog);
        setModels(modelConfigSnapshot.models);
        setDefaultModelId(modelConfigSnapshot.defaultModelId);
        setRoutingRoutes(modelConfigSnapshot.routingRoutes);
      }
      setModelConfigSnapshot(null);
      setModelConfigOpen(false);
      setModelsError(null);
    },
    [modelConfigSnapshot],
  );

  const persistModelConfig = useCallback(async (enabled: boolean) => {
    if (await persistDraft("save", { enabled, reportError: setModelConfigError })) {
      closeModelConfig(true);
    }
  }, [closeModelConfig, persistDraft, setModelConfigError]);

  const serviceModelChoices = useMemo(() => {
    const choices = new Map(models.map((model) => [model.model_id, model]));
    for (const model of loadedConfig?.experimental_model_catalog_reset_models ?? []) {
      if (!choices.has(model.model_id)) choices.set(model.model_id, model);
    }
    return choices;
  }, [loadedConfig?.experimental_model_catalog_reset_models, models]);

  const openContextConfig = useCallback(() => {
    if (configBusy) return;
    setContextConfigSnapshot({
      enabled: contextOverrideEnabled,
      contextWindowInput,
      compactLimitInput,
    });
    setNotice(null);
    setError(null);
    setContextConfigError(null);
    setContextConfigOpen(true);
  }, [configBusy, compactLimitInput, contextOverrideEnabled, contextWindowInput, setError]);

  const closeContextConfig = useCallback(
    (apply: boolean) => {
      contextReloadRequest.current += 1;
      contextReloadPending.current = false;
      setContextConfigReloading(false);
      if (!apply && contextConfigSnapshot) {
        setContextOverrideEnabled(contextConfigSnapshot.enabled);
        setContextWindowInput(contextConfigSnapshot.contextWindowInput);
        setCompactLimitInput(contextConfigSnapshot.compactLimitInput);
      }
      setContextConfigSnapshot(null);
      setContextConfigOpen(false);
    },
    [contextConfigSnapshot],
  );

  // A conflict blocks writes, not recovery. Only this explicit action replaces
  // the draft, and closing/replacing the dialog invalidates a pending read.
  const reloadContextConfig = useCallback(async () => {
    if (busy || loading || checkingConfig || contextConfigSaving || contextReloadPending.current) return;
    const request = ++contextReloadRequest.current;
    const session = configSession.current;
    contextReloadPending.current = true;
    setContextConfigReloading(true);
    setContextConfigError(null);
    try {
      const config = await loadCodexLaunchPreviewConfig(instanceId, usesServiceCatalog, accountId);
      if (session !== configSession.current || request !== contextReloadRequest.current) return;
      const latest = configLoadInputs.current;
      const routing = latest.selectedInstance?.modelRouting;
      const routes = normalizeCodexModelRoutingRoutes(routing?.routes ?? [], latest.accounts);
      applyLoadedConfig(config);
      setLoadedTarget(previewTargetKey);
      setLoadedInstanceKey(latest.selectedInstance ? codexLaunchPreviewInstanceConfigKey(latest.selectedInstance) : null);
      setRoutingEnabled(Boolean(routing?.enabled));
      setRoutingRoutes(routes);
      setMixedCatalog(routing?.catalog);
      setContextConfigSnapshot({
        enabled: config.detected_model_context_window !== undefined || config.detected_auto_compact_token_limit !== undefined,
        contextWindowInput: config.detected_model_context_window?.toString() ?? "",
        compactLimitInput: resolveStoredCompactLimitInput(config.detected_model_context_window, config.detected_auto_compact_token_limit),
      });
      setConfigLoadError(null);
      setError(null);
      setNotice(null);
    } catch (loadError) {
      if (session !== configSession.current || request !== contextReloadRequest.current) return;
      const code = String(loadError).replace(/^Error:\s*/, "");
      setContextConfigError(code === CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT
        ? t("codex.launchPreview.configLoadTimeout")
        : t("instances.form.codexQuickConfig.loadFailed", { error: code }));
    } finally {
      if (session === configSession.current && request === contextReloadRequest.current) {
        contextReloadPending.current = false;
        setContextConfigReloading(false);
      }
    }
  }, [applyLoadedConfig, busy, checkingConfig, contextConfigSaving, instanceId, loading, accountId, usesServiceCatalog, previewTargetKey, setError, t]);

  /** 「应用上下文」直接落盘：立即写入 model_context_window / 自动压缩阈值，
   *  失败时保留弹框并在弹框内提示，避免用户以为已保存但 config.toml 没有变化。 */
  const applyContextConfig = useCallback(async () => {
    if (configBusy || contextConfigSaving || !loadedConfig) return;
    const contextWindow = Number.parseInt(contextWindowInput, 10);
    const compactLimit = compactLimitInput.trim()
      ? Number.parseInt(compactLimitInput, 10)
      : undefined;
    if (
      contextOverrideEnabled &&
      (!Number.isSafeInteger(contextWindow) || contextWindow <= 0)
    ) {
      setContextConfigError(
        t("codex.experimentalModelCatalog.models.validation.contextWindow"),
      );
      return;
    }
    if (
      contextOverrideEnabled &&
      compactLimit !== undefined &&
      (!Number.isSafeInteger(compactLimit) || compactLimit <= 0)
    ) {
      setContextConfigError(
        t("codex.experimentalModelCatalog.models.validation.autoCompact"),
      );
      return;
    }
    if (
      contextOverrideEnabled &&
      compactLimit !== undefined &&
      compactLimit >= contextWindow
    ) {
      setContextConfigError(
        t("codex.experimentalModelCatalog.models.validation.autoCompactRange"),
      );
      return;
    }
    setContextConfigError(null);
    setContextConfigSaving(true);
    const session = configSession.current;
    configWritePending.current = true;
    setCheckingConfig(true);
    try {
      // 与「保存」一致：写入前重读一次配置，外部已改动时拒绝应用，
      // 避免「应用上下文」绕过校验、静默覆盖别处的修改。
      const latest = await loadCodexLaunchPreviewConfig(instanceId, usesServiceCatalog, accountId);
      if (session !== configSession.current) return;
      if (
        codexLaunchPreviewQuickConfigKey(latest) !==
        codexLaunchPreviewQuickConfigKey(loadedConfig)
      ) {
        setConfigLoadError("CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED");
        return;
      }
      setCheckingConfig(false);
      let saved = await saveCodexInstanceQuickConfig(
        instanceId,
        contextOverrideEnabled ? contextWindow : undefined,
        contextOverrideEnabled ? compactLimit : undefined,
        catalogEnabled,
        models,
        defaultModelId,
      );
      saved = { ...saved, preview_account_catalog_modes: latest.preview_account_catalog_modes };
      rememberCodexLaunchPreviewConfig(instanceId, saved, usesServiceCatalog, accountId);
      if (session !== configSession.current) return;
      applyLoadedConfig(saved);
      setContextConfigSnapshot(null);
      setContextConfigOpen(false);
      setNotice(
        t("codex.modelProviders.quickConfig.saveSuccess", "当前 Codex 配置已保存"),
      );
    } catch (saveError) {
      if (session !== configSession.current) return;
      setContextConfigError(String(saveError).replace(/^Error:\s*/, ""));
    } finally {
      if (session === configSession.current) {
        configWritePending.current = false;
        setCheckingConfig(false);
        setContextConfigSaving(false);
      }
    }
  }, [
    applyLoadedConfig,
    catalogEnabled,
    compactLimitInput,
    configBusy,
    contextConfigSaving,
    contextOverrideEnabled,
    contextWindowInput,
    defaultModelId,
    instanceId,
    loadedConfig,
    accountId,
    usesServiceCatalog,
    models,
  ]);

  const handleAuxiliaryAction = useCallback(
    async (action: CodexLaunchPreviewAction) => {
      if (busy || action.disabled || !action.onAction) return;
      if (action.id === "cli") {
        await handleExecute(true, action);
        return;
      }
      setRunningActionId(action.id);
      setNotice(null);
      setError(null);
      try {
        await action.onAction();
      } catch (actionError) {
        if (!isCodexLaunchCancelled(actionError)) {
          setError(String(actionError).replace(/^Error:\s*/, ""));
        }
      } finally {
        setRunningActionId(null);
      }
    },
    [busy, handleExecute, setError],
  );

  useEscCloseTopmost(modelConfigOpen && !busy && !checkingConfig, () => closeModelConfig(false), modelDialog);
  useEscCloseTopmost(contextConfigOpen && !busy && !contextConfigSaving, () => closeContextConfig(false), contextDialog);
  useEscCloseTopmost(Boolean(manualRefreshResult) && !forceRefreshing, closeManualRefreshResult, refreshDialog);

  const handleReauthorize = useCallback((retryInstanceLaunchAfterOAuth = false) => {
    if (!account || !isStandardCodexOAuthAccount(account) || busy) return;
    closeManualRefreshResult();
    onClose();
    window.dispatchEvent(
      new CustomEvent("app-request-navigate", { detail: "codex" }),
    );
    requestCodexOpenAddAccount({
      tab: "oauth",
      targetAccountId: account.id,
      ...(retryInstanceLaunchAfterOAuth && mode === "instance"
        ? {
            retryInstanceLaunchAfterOAuth: true,
            retryInstanceId: instanceId,
          }
        : {}),
    });
  }, [account, busy, closeManualRefreshResult, instanceId, mode, onClose]);

  const handleManualRefreshReauthorize = useCallback(() => {
    if (!manualRefreshResult?.requiresReauth) return;
    handleReauthorize(true);
  }, [handleReauthorize, manualRefreshResult?.requiresReauth]);

  const renderFooterAction = (action: CodexLaunchPreviewAction) => {
    const Icon = PREVIEW_ICONS[action.id];
    const label = action.id === "provider" ? t("common.quickActions.provider") : action.label;
    return (
      <button
        key={action.id}
        type="button"
        data-quick={action.id}
        data-quick-label={label}
        data-quick-menu={PREVIEW_MORE.includes(action.id) || action.tone === "danger"}
        className={`btn btn-secondary codex-launch-preview-action-button ${action.tone === "danger" ? "is-danger" : ""}`}
        title={action.description || label}
        onClick={() => void handleAuxiliaryAction(action)}
        disabled={busy || (action.id === "cli" && (configBusy || !!launchBlockedReason || platformLaunch?.canLaunch === false)) || action.disabled || !action.onAction}
      >
        {Icon && <Icon size={15} />}
        {runningActionId === action.id ? t("common.loading") : label}
      </button>
    );
  };

  const providerAccessModeLabel =
    providerAccessMode === DEEPSEEK_ACCESS_MODE_DIRECT
      ? t(isDeepSeekSubject ? "codex.deepSeek.start.directMode" : "codex.launchPreview.providerAccessDirect")
      : providerAccessMode === DEEPSEEK_ACCESS_MODE_CDP
        ? t("codex.deepSeek.start.cdpMode", "CDP 注入")
        : providerAccessMode === DEEPSEEK_ACCESS_MODE_GATEWAY
          ? t("codex.deepSeek.start.gatewayMode", "网关列出")
          : t("codex.launchPreview.providerAccessAutomatic");

  const providerAccessModeOptions: {
    id: DeepSeekAccessMode;
    label: string;
    pros: string;
    cons: string;
  }[] = ([
    {
      id: DEEPSEEK_ACCESS_MODE_GATEWAY,
      label: t("codex.deepSeek.start.gatewayMode", "网关列出"),
      pros: t(
        "codex.launchPreview.accessModeGatewayPros",
        "优点：支持在 Codex 内切换模型，可绑定 OAuth 的 GPT 账号并转发生图。",
      ),
      cons: t(
        "codex.launchPreview.accessModeGatewayCons",
        "缺点：需要实例本地网关，速度略低于直连。",
      ),
    },
    {
      id: DEEPSEEK_ACCESS_MODE_CDP,
      label: t("codex.deepSeek.start.cdpMode", "CDP 注入"),
      pros: t(
        "codex.launchPreview.accessModeCdpPros",
        "优点：速度与直连一致，可在官方模型列表切换 Flash / Pro。",
      ),
      cons: t(
        "codex.launchPreview.accessModeCdpCons",
        "缺点：需要注入官方客户端，不支持绑定 OAuth 与生图转发。",
      ),
    },
    {
      id: DEEPSEEK_ACCESS_MODE_DIRECT,
      label: t(isDeepSeekSubject ? "codex.deepSeek.start.directMode" : "codex.launchPreview.providerAccessDirect"),
      pros: t(
        "codex.launchPreview.accessModeDirectPros",
        "优点：不经网关，速度最快。",
      ),
      cons: t(
        "codex.launchPreview.accessModeDirectCons",
        "缺点：不能在 Codex 内切换模型，也没有 OAuth 与生图转发。",
      ),
    },
  ] as {
    id: DeepSeekAccessMode;
    label: string;
    pros: string;
    cons: string;
  }[]);
  const providerAccessHints = {
    gateway: t("codex.launchPreview.providerAccessGatewayHint"),
    direct: t("codex.deepSeek.start.directUpstreamHint"),
    cdp: t("codex.launchPreview.providerAccessCdpHint"),
  };

  const selectedImageGenAccounts = configuredImageAccountIds(imageGenAccountIds, accounts, imageModelConfig.model, imageGenAccountModels, imageModelConfig.deletedModels)
    .map((id) => accounts.find((item) => item.id === id))
    .filter((item): item is CodexAccount => Boolean(item));

  return (
    <>
      <div className="modal-overlay codex-launch-preview-overlay" inert={childDialogOpen} aria-hidden={childDialogOpen || undefined}>
        <div ref={dialog} tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby="codex-launch-preview-title" className="modal codex-launch-preview-modal">
          <div className="modal-header">
            <div className="codex-launch-preview-title-icon">
              <Play size={18} />
            </div>
            <div className="codex-launch-preview-heading">
              <h2 id="codex-launch-preview-title">
                {localCliPreview ? [t("remoteEnv.localShort"), t("common.cliQuickLaunch")].join(" · ")
                  : t(remoteLabel ? "remoteEnv.switchRemoteAction" : "codex.launchPreview.title")}
              </h2>
            </div>
            <button
              type="button"
              className="modal-close"
              onClick={requestClose}
              disabled={busy}
              aria-label={t("common.close", "关闭")}
            >
              <X />
            </button>
          </div>

          <div className="modal-body">
            {awaitingAccount ? <>
              <ModalErrorMessage message={accountReadError} scrollKey={accountReadErrorScrollKey} />
              {accountReadStatus !== 'failed' && <p role="status">{t('common.loading')}</p>}
            </> : <>
            <ModalErrorMessage message={contextConfigOpen || modelConfigOpen ? null : configErrorMessage || error} scrollKey={errorScrollKey} />
            {(loading || checkingConfig) && (
              <div className="codex-launch-preview-config-status" role="status">
                <RefreshCw size={14} className="spin" />
                <span>{t(loadedConfig ? "codex.launchPreview.configRefreshing" : "codex.launchPreview.configLoading")}</span>
              </div>
            )}
            {configErrorMessage && !loading && (
              <div className="codex-launch-preview-config-status">
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  disabled={busy || checkingConfig}
                  onClick={() => {
                    retainDraftOnReload.current = dirty && loadedTarget === previewTargetKey &&
                      !instanceConfigChanged && configLoadError !== "CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED";
                    setConfigReload((value) => value + 1);
                  }}
                >
                  <RefreshCw size={14} />
                  {t("common.retry")}
                </button>
              </div>
            )}

            <section className="codex-launch-preview-summary-card">
              <div className="codex-launch-preview-summary-head">
                <div className="codex-launch-preview-subject">
                  <div className="codex-launch-preview-subject-icon">
                    {platformLaunch?.icon ?? subjectIcon}
                  </div>
                  <div className="codex-launch-preview-subject-copy">
                    <div className="codex-launch-preview-subject-title-row">
                      <strong title={accountLabel}>{accountLabel}</strong>
                      {platformLaunch?.badge ?? (account && mode !== "apiService" ? (
                        <CodexAccountPlanBadge account={account} />
                      ) : (
                        <span className="codex-launch-preview-plan-badge">{displayBadgeLabel}</span>
                      ))}
                      {summary?.statusLabel && (
                        <span
                          className={`codex-launch-preview-status-badge ${
                            summary.statusTone ?? "neutral"
                          }`}
                        >
                          {summary.statusLabel}
                        </span>
                      )}
                    </div>
                    {displayContextText && <span title={displayContextText}>{displayContextText}</span>}
                  </div>
                </div>
                {remoteLabel ? (
                  <div className="codex-launch-preview-target">
                    <strong title={remoteLabel}>{t("remoteEnv.currentRemotePrefix")} · {remoteLabel}</strong>
                  </div>
                ) : <div className="codex-launch-preview-summary-controls">
                  {!platformLaunch && <CodexSpeedControl
                    key={`${mode}:${instanceId}:${accountId}`}
                    scope={mode === "apiService" ? "api" : mode === "instance" ? "instance" : "account"}
                    account={account} instanceId={instanceId} disabled={busy && !speedSaving}
                    onSavingChange={setSpeedSaving} onError={setError} />}
                  <div
                    className={`codex-launch-preview-target${
                      (platformLaunch && mode !== "instance") || (instanceOptions?.length && onInstanceChange)
                        ? " is-switchable"
                        : ""
                    }`}
                  >
                    <span>
                      {t(
                        "codex.sessionManager.repairModal.targetInstance",
                        "目标实例",
                      )}
                    </span>
                    {(platformLaunch && mode !== "instance") || (instanceOptions?.length && onInstanceChange) ? (
                      <SingleSelectDropdown
                        value={platformLaunch?.target ?? instanceId}
                        options={platformLaunch?.options ?? instanceOptions ?? []}
                        onChange={(nextInstanceId) =>
                          platformLaunch ? platformLaunch.setTarget(nextInstanceId) : void handleInstanceChange(nextInstanceId)
                        }
                        className="codex-launch-preview-instance-select"
                        menuClassName="codex-launch-preview-instance-menu"
                        disabled={busy || (!platformLaunch && (checkingConfig || (!configReady && loadedTarget === previewTargetKey && dirty)))}
                        ariaLabel={t(
                          "codex.sessionManager.repairModal.targetInstance",
                          "目标实例",
                        )}
                        menuWidth={260}
                      />
                    ) : (
                      <>
                        <strong>
                          {instanceLabel ||
                            t("instances.defaultName", "默认实例")}
                        </strong>
                        <ArrowRight size={16} />
                      </>
                    )}
                  </div>
                </div>}
              </div>

              {platformLaunch ? platformLaunch.quota : <>
              {(displayQuotaItems.length > 0 || getCodexSkydiveUsage(account)) && (
                <div className="codex-launch-preview-quota">
                  <CodexQuotaMiniRows items={displayQuotaItems} account={account ?? undefined} t={t} />
                </div>
              )}

              {[accountFacts, tokenExpiryFacts].map((facts, group) => facts.length > 0 && (
                <div className="codex-launch-preview-facts" key={group}>
                  {facts.map((fact, index) => (
                    <div
                      key={`${fact.label}-${index}`}
                      className={[
                        fact.wide ? "is-wide" : "",
                        fact.tone ? `is-${fact.tone}` : "",
                      ]
                        .filter(Boolean)
                        .join(" ")}
                    >
                      <span>{fact.label}</span>
                      <strong
                        className={fact.monospace ? "is-monospace" : undefined}
                        title={fact.value}
                      >
                        {fact.value}
                      </strong>
                    </div>
                  ))}
                </div>
              ))}

              {tokenExpiryFacts.length > 0 && (
                <p className="codex-launch-preview-token-note">
                  {t("codex.launchPreview.tokenExpiryDescription")}
                </p>
              )}

              {!remoteLabel && <p className="codex-launch-preview-token-note">
                {t(mode === "apiService" ? "codex.speed.apiHint" : "codex.speed.launchHint")}
              </p>}

              {summary?.usage &&
                (summary.usage.requests ||
                  summary.usage.tokens ||
                  summary.usage.cost ||
                  summary.usage.extraValue) && (
                  <div className="codex-launch-preview-usage">
                    <div className="codex-launch-preview-usage-title">
                      <BarChart3 size={15} />
                      <span>{summary.usage.label}</span>
                    </div>
                    <div className="codex-launch-preview-usage-grid">
                      {summary.usage.requests && (
                        <div>
                          <span>
                            {t("codex.localAccess.stats.requests", "总请求数")}
                          </span>
                          <strong>{summary.usage.requests}</strong>
                        </div>
                      )}
                      {summary.usage.tokens && (
                        <div>
                          <span>
                            {t("codex.localAccess.stats.tokens", "总 Token 数")}
                          </span>
                          <strong>{summary.usage.tokens}</strong>
                        </div>
                      )}
                      {(summary.usage.cost || summary.usage.extraValue) && (
                        <div>
                          {summary.usage.cost && (
                            <>
                              <span>
                                {t(
                                  "codex.localAccess.stats.estimatedCost",
                                  "估算价值",
                                )}
                              </span>
                              <strong>{summary.usage.cost}</strong>
                            </>
                          )}
                          {summary.usage.extraValue && (
                            <div className="codex-launch-preview-usage-extra">
                              <span>{summary.usage.extraLabel}</span>
                              <strong>{summary.usage.extraValue}</strong>
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  </div>
                )}

              </>}
              {summary?.tags && summary.tags.length > 0 && (
                <div className="codex-launch-preview-tags">
                  {summary.tags.slice(0, 8).map((tag) => (
                    <span key={tag}>{tag}</span>
                  ))}
                  {summary.tags.length > 8 && (
                    <span>+{summary.tags.length - 8}</span>
                  )}
                </div>
              )}
            </section>

            {!remoteLabel && <div className="codex-launch-preview-tool-list">
              {!platformLaunch && isApiKeySubject && mode !== "apiService" && (
                <section className="codex-launch-preview-tool-row">
                  <div className="codex-launch-preview-tool-icon">
                    <Route size={16} />
                  </div>
                  <div className="codex-launch-preview-tool-copy">
                    <h3>{t("codex.modelProviders.enableMode.label")}</h3>
                    <p>
                      {t(
                        "codex.launchPreview.accessModeDescription",
                        "选择该供应商的启动方式；不同方式在模型切换、OAuth 与生图转发上不同。",
                      )}
                    </p>
                    {!providerAccessModes.includes(DEEPSEEK_ACCESS_MODE_DIRECT) && (
                      <div className="codex-launch-preview-tool-meta">
                        <span>{providerAccessHints.gateway}</span>
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    className="btn btn-outline btn-sm codex-launch-preview-tool-action codex-launch-preview-dropdown-trigger"
                    onClick={(event) => { rememberChildTrigger(event); setProviderAccessModeDialogOpen(true); }}
                    disabled={busy}
                  >
                    <span>{providerAccessModeLabel}</span>
                    <ChevronDown size={14} />
                  </button>
                </section>
              )}

              {/* API 服务的生图转发由下面的可操作行承接，这里只渲染供应商账号的只读/可编辑行。 */}
              {providerRowsVisible && !providerAccessModeReadOnly && (
                <section className="codex-launch-preview-tool-row">
                  <div className="codex-launch-preview-tool-icon">
                    <ImagePlus size={16} />
                  </div>
                  <div className="codex-launch-preview-tool-copy">
                    <h3>
                      {t("codex.launchPreview.imageGenTitle", "启用生图")}
                    </h3>
                    <p>
                      {t(
                        "codex.deepSeek.start.imageGenHint",
                        "对话仍由该供应商的模型处理；生图由所选 OAuth 或支持当前图片模型的 API Key 来源执行。",
                      )}
                    </p>
                    {providerAccessModeReadOnly && (
                      <div className="codex-launch-preview-tool-meta">
                        <span>
                          {t(
                            "codex.launchPreview.imageGenApiServiceFixed",
                            "API 服务的生图转发在「API 服务 → 设置」里统一管理，这里只展示当前状态。",
                          )}
                        </span>
                      </div>
                    )}
                    <div className="codex-launch-preview-tool-meta">
                      {imageGenEnabled && (
                        <span className="is-enabled">
                          {selectedImageGenAccounts.length > 0
                            ? t("codex.deepSeek.start.imageGenSelected", {
                                count: selectedImageGenAccounts.length,
                                defaultValue: "已选 {{count}} 个账号",
                              })
                            : t(
                                "codex.deepSeek.start.imageGenEmpty",
                                "尚未选择账号",
                              )}
                        </span>
                      )}
                      {imageGenEnabled &&
                        selectedImageGenAccounts.slice(0, 4).map((item) => (
                          <span key={item.id}>
                            {resolveCodexAccountDisplayName(item, t("common.apiKeyAccount"))}
                          </span>
                        ))}
                    </div>
                  </div>
                  <div className="codex-launch-preview-tool-controls">
                    <label className="codex-launch-preview-checkbox">
                      <input
                        type="checkbox"
                        checked={imageGenEnabled}
                        disabled={busy || providerAccessModeReadOnly}
                        onChange={(event) => {
                          if (!event.target.checked) {
                            setImageGenEnabled(false);
                            setImageGenAccountIds([]);
                            return;
                          }
                          rememberChildTrigger(event);
                          if (!imageGenAvailable) {
                            setImageGenModeSwitchOpen(true);
                            return;
                          }
                          setImageGenEnabled(true);
                          setImageGenPickerOpen(true);
                        }}
                      />
                      <span>{t("common.enable")}</span>
                    </label>
                    <button
                      type="button"
                      className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                      disabled={busy || providerAccessModeReadOnly || !imageGenEnabled}
                      onClick={(event) => { rememberChildTrigger(event); setImageGenPickerOpen(true); }}
                    >
                      {t("codex.deepSeek.start.imageGenPick", "选择生图来源")}
                    </button>
                  </div>
                </section>
              )}

              {platformLaunch?.fields}
              {mode !== "apiService" &&
                account &&
                isStandardCodexOAuthAccount(account) &&
                (selectedInstance?.launchMode ?? "app") !== "cli" && (
                  <CodexModelRoutingFields
                    variant="row"
                    disabled={configBusy || !selectedInstance}
                    errorMessage={configErrorMessage || error}
                    enabled={routingEnabled}
                    routes={routingRoutes}
                    accounts={accounts}
                    running={Boolean(selectedInstance?.running)}
                    onEnabledChange={(nextEnabled) => {
                      if (configBusy) return;
                      if (!nextEnabled) {
                        persistRoutingDisableRef.current = true;
                      }
                      setRoutingEnabled(nextEnabled);
                    }}
                    onRoutesChange={(nextRoutes) => {
                      if (!configBusy) setRoutingRoutes(nextRoutes);
                    }}
                    onAccountsRefresh={fetchAccounts}
                  />
                )}
              {imageForwardAction?.control && (
                <section className="codex-launch-preview-tool-row">
                  <div className="codex-launch-preview-tool-icon">
                    <ImagePlus size={16} />
                  </div>
                  <div className="codex-launch-preview-tool-copy">
                    <h3>
                      {t("codex.launchPreview.imageGenTitle", "启用生图")}
                    </h3>
                    <p>
                      {t(
                        "codex.deepSeek.start.imageGenHint",
                        "仅网关模式支持。对话仍由该供应商的模型处理；生图由所选 OAuth 或支持当前图片模型的 API Key 来源执行。",
                      )}
                    </p>
                    {imageForwardAction.meta}
                  </div>
                  <div className="codex-launch-preview-tool-controls">
                    {imageForwardAction.control}
                  </div>
                </section>
              )}
              {!platformLaunch && ((oauthBinding && account && isCodexApiKeyAccount(account)) ||
                mode === "apiService") && (
                <section className="codex-launch-preview-tool-row">
                  <div className="codex-launch-preview-tool-icon">
                    <Link2 size={16} />
                  </div>
                  <div className="codex-launch-preview-tool-copy">
                    <h3>{t("codex.api.oauthBinding.label", "OAuth 绑定")}</h3>
                    <p>
                      {t(
                        "codex.launchPreview.oauthBindingHint",
                        "绑定后启动与普通账号没有任何差异，可使用 OAuth 的全部能力（远端压缩，浏览器操作，各类插件等）；对话仍由当前 API Key 供应商处理。",
                      )}
                    </p>
                    <div className="codex-launch-preview-tool-meta">
                      <span>
                        {oauthBinding?.boundAccountLabel ||
                          t("codex.api.oauthBinding.unbound", "未绑定")}
                      </span>
                      {oauthBinding?.needsReauth && (
                        <span
                          className="codex-status-pill quota-error"
                          title={oauthBinding.reauthDescription || undefined}
                        >
                          <CircleAlert size={12} />
                          {t("codex.authError.badge", "授权异常")}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="codex-launch-preview-tool-controls">
                    {oauthBinding?.needsReauth && onReauthorizeOAuth && (
                      <button
                        type="button"
                        className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                        onClick={onReauthorizeOAuth}
                        disabled={busy}
                      >
                        {t("common.reauthorize", "重新授权")}
                      </button>
                    )}
                    {onBindOAuth && (
                      <button
                        type="button"
                        className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                        onClick={onBindOAuth}
                        disabled={busy}
                      >
                        {oauthBinding?.boundAccountLabel
                          ? t(
                              "codex.launchPreview.oauthBindingChange",
                              "更换",
                            )
                          : t("codex.api.oauthBinding.action", "绑定 OAuth")}
                      </button>
                    )}
                  </div>
                </section>
              )}
              {!platformLaunch && <><section className="codex-launch-preview-tool-row">
                <div className="codex-launch-preview-tool-icon">
                  <SlidersHorizontal size={16} />
                </div>
                <div className="codex-launch-preview-tool-copy">
                  <h3>
                    {t("codex.contextOverride.title", "上下文管理")}
                  </h3>
                  <p>
                    {t(
                      "codex.contextOverride.dialogDescription",
                      "对当前 Codex 实例的所有账号生效，切号后保持不变；可选择跟随官方、预设或自定义。",
                    )}
                  </p>
                  <div className="codex-launch-preview-tool-meta">
                    <span className={contextOverrideEnabled ? "is-enabled" : ""}>
                      {loading
                        ? t("common.loading", "加载中...")
                        : contextOverridePreset === "preset_516k"
                          ? "516K / 464K"
                          : contextOverridePreset === "preset_1m"
                            ? "1M / 900K"
                            : contextOverridePreset === "custom"
                              ? t("codex.contextOverride.custom", "自定义上下文")
                              : t("codex.contextOverride.followOfficial", "跟随官方")}
                    </span>
                    {contextOverridePreset === "custom" && contextWindowInput && (
                      <span>
                        {t(
                          "codex.experimentalModelCatalog.models.contextWindow",
                          "上下文窗口",
                        )}：{contextWindowInput}
                      </span>
                    )}
                  </div>
                </div>
                <button
                  type="button"
                  className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                  onClick={(event) => { rememberChildTrigger(event); openContextConfig(); }}
                  disabled={configBusy}
                >
                  {contextOverrideEnabled
                    ? t("codex.contextOverride.manage", "管理上下文")
                    : t("codex.contextOverride.adjust", "调整上下文")}
                </button>
              </section>
              {usesServiceCatalog && compaction && (
                <section className="codex-launch-preview-tool-row">
                  <div className="codex-launch-preview-tool-icon">
                    <Minimize2 size={16} />
                  </div>
                  <div className="codex-launch-preview-tool-copy">
                    <h3>{t("codex.apiService.models.compactionModel")}</h3>
                    <p>{t("codex.apiService.models.compactionHint")}</p>
                  </div>
                  <SingleSelectDropdown
                    className="codex-compaction-select"
                    variant="compact"
                    ariaLabel={t("codex.apiService.models.compactionModel")}
                    disabled={configBusy}
                    value={compaction.model}
                    placeholder={compaction.model}
                    onChange={(model) => void saveCompactionModel(model)}
                    search={{
                      label: t("workspaceUi.searchModels"),
                      emptyLabel: t("workspaceUi.noMatches"),
                    }}
                    menuWidth={276}
                    menuMaxHeight={280}
                    options={[
                      { value: "", label: t("codex.apiService.models.compactionFollow") },
                      ...Array.from(new Set(["gpt-6-luna", compaction.model, ...compaction.ids]))
                        .filter((id) => id && !/(?:^|\/)(?:gpt-image-|grok-imagine-|codex-auto-review$)/i.test(id))
                        .map((id) => ({ value: id, label: id })),
                    ]}
                  />
                </section>
              )}
              {!isDeepSeekSubject && (
                <section className="codex-launch-preview-tool-row">
                  <div className="codex-launch-preview-tool-icon">
                    <SlidersHorizontal size={16} />
                  </div>
                  <div className="codex-launch-preview-tool-copy">
                    <h3>{t("codex.modelManagement.title", "模型管理")}</h3>
                    <p>
                      {previewSourceDescription}
                    </p>

                    <div className="codex-launch-preview-tool-meta">
                      <span className={catalogEnabled ? "is-enabled" : ""}>
                        {loading
                          ? t("common.loading", "加载中...")
                          : catalogEnabled
                            ? t("codex.modelManagement.enabled", "已开启")
                            : t("codex.modelManagement.disabled", "已关闭")}
                      </span>
                      {catalogEnabled && showInstanceModels && (
                        <span>
                          {t("codex.launchPreview.defaultModel", "默认模型")}：
                          {defaultModelLabel}
                        </span>
                      )}
                      {showInstanceModels && picker.models.length > 0 && (
                        <span>
                          {t("codex.api.modelCatalog.count", {
                            count: picker.models.length,
                            defaultValue: "{{count}} 个模型",
                          })}
                        </span>
                      )}
                    </div>
                    {!loading && showInstanceModels && picker.models.length > 0 && (
                      <div className="codex-launch-preview-model-chips">
                        {picker.models.slice(0, 6).map((model) => (
                          <span key={model.model_id} title={model.model_id}>
                            {model.display_name || model.model_id}
                          </span>
                        ))}
                        {picker.models.length > 6 && <span>+{picker.models.length - 6}</span>}
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                    onClick={(event) => { rememberChildTrigger(event); void openModelConfig(); }}
                    disabled={configBusy || Boolean(unavailable)}
                  >
                    {catalogEnabled
                      ? t("codex.modelManagement.manage", "管理模型")
                      : t("codex.modelManagement.enable", "开启模型管理")}
                  </button>
                </section>
              )}

              <details className="codex-launch-preview-maintenance-group">
                <summary className="codex-launch-preview-maintenance-summary">
                  <Wrench size={14} aria-hidden="true" />
                  <span>
                    {t(
                      "codex.launchPreview.advancedMaintenanceTitle",
                      "维护与诊断工具",
                    )}
                  </span>
                  <ChevronDown
                    size={14}
                    className="codex-launch-preview-maintenance-chevron"
                    aria-hidden="true"
                  />
                </summary>
                <div className="codex-launch-preview-maintenance-items">
                  {!isDeepSeekSubject && mode !== "apiService" && (
                    <section className="codex-launch-preview-tool-row">
                      <div className="codex-launch-preview-tool-icon">
                        <RefreshCw size={16} />
                      </div>
                      <div className="codex-launch-preview-tool-copy">
                        <h3>{t("codex.launchPreview.forceRefreshTitle")}</h3>
                        <p>{t("codex.launchPreview.forceRefreshDescription")}</p>
                        <div className="codex-launch-preview-tool-meta">
                          <span>
                            {account && isStandardCodexOAuthAccount(account)
                              ? t("codex.launchPreview.forceRefreshReady")
                              : t("codex.launchPreview.forceRefreshUnavailable")}
                          </span>
                        </div>
                      </div>
                      <button
                        type="button"
                        className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                        onClick={(event) => { rememberChildTrigger(event); void handleForceRefresh(); }}
                        disabled={
                          busy || !account || !isStandardCodexOAuthAccount(account)
                        }
                      >
                        {forceRefreshing
                          ? t("codex.launchPreview.forceRefreshRunning")
                          : t("codex.launchPreview.forceRefreshAction")}
                      </button>
                    </section>
                  )}
                  <CodexConfigMaintenance preview instanceId={instanceId} disabled={busy}
                    onChanged={() => setConfigReload(value => value + 1)} />
                  <section className="codex-launch-preview-tool-row">
                    <div className="codex-launch-preview-tool-icon">
                      <Wrench size={16} />
                    </div>
                    <div className="codex-launch-preview-tool-copy">
                      <h3>
                        {t(
                          "codex.sessionManager.actions.repairVisibility",
                          "修复可见性",
                        )}
                      </h3>
                      <p>
                        {t(
                          "codex.sessionManager.repairModal.modeQuickDesc",
                          "只校正官方 state DB 和会话文件首条元数据，适合日常切号后恢复。",
                        )}
                      </p>
                      <div className="codex-launch-preview-tool-meta">
                        <span>
                          {t(
                            "codex.sessionManager.repairModal.modeQuick",
                            "快速修复",
                          )}
                        </span>
                        <span>{t("codex.launchPreview.notApplied")}</span>
                      </div>
                    </div>
                    <button
                      type="button"
                      className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                      onClick={(event) => {
                        rememberChildTrigger(event);
                        setRepairKind("visibility");
                        setRepairOpen(true);
                      }}
                      disabled={busy}
                    >
                      {t(
                        "codex.sessionManager.actions.repairVisibility",
                        "修复可见性",
                      )}
                    </button>
                  </section>
                  <section className="codex-launch-preview-tool-row">
                    <div className="codex-launch-preview-tool-icon">
                      <Wrench size={16} />
                    </div>
                    <div className="codex-launch-preview-tool-copy">
                      <h3>{t("codex.sessionManager.actions.repairIndex")}</h3>
                      <p>{t("codex.sessionManager.repairModal.modeHistoryDesc")}</p>
                    </div>
                    <button
                      type="button"
                      className="btn btn-outline btn-sm codex-launch-preview-tool-action"
                      onClick={(event) => {
                        rememberChildTrigger(event);
                        setRepairKind("history");
                        setRepairOpen(true);
                      }}
                      disabled={busy}
                    >
                      {t("codex.sessionManager.actions.repairIndex")}
                    </button>
                  </section>
                </div>
              </details></>}
            </div>}

            {notice && (
              <div className="codex-launch-preview-notice">
                <Save size={14} />
                <span>{notice}</span>
              </div>
            )}
            {configReady && dirty && !notice && (
              <div className="codex-launch-preview-dirty">
                <CircleAlert size={14} />
                <span>{t("codex.launchPreview.unsavedConfig")}</span>
              </div>
            )}
            </>}
          </div>

          <div className="modal-footer codex-launch-preview-footer">
            <div className="codex-launch-preview-footer-main">
              <div className="codex-launch-preview-footer-start">
                {!awaitingAccount && (
                  <QuickActions key={previewScope} scope={previewScope} variant="preview" priority={PREVIEW_PRIORITY}>
                    {footerToolActions.filter(action => !action.control).map(renderFooterAction)}
                  </QuickActions>
                )}
                {!awaitingAccount && footerToolActions.map(action => action.control && (
                  <div key={action.id} className="codex-launch-preview-action-item has-control" title={action.description}>
                    <span className="codex-launch-preview-action-label">{action.label}</span>{action.control}
                  </div>
                ))}
              </div>
              <div className="codex-launch-preview-footer-primary">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={requestClose}
                >
                  {t("common.close", "关闭")}
                </button>
                {!awaitingAccount && account && isStandardCodexOAuthAccount(account) && (
                  <button
                    type="button"
                    className="btn btn-outline"
                    onClick={() => handleReauthorize()}
                    disabled={busy}
                  >
                    <KeyRound size={15} />
                    {t("common.reauthorize", "重新授权")}
                  </button>
                )}
                {awaitingAccount ? accountReadStatus === 'failed' && (
                  <button type="button" className="btn btn-primary" onClick={retryAccountRead}>{t('common.retry')}</button>
                ) : remoteLabel ? (
                  <button type="button" className="btn btn-primary"
                    disabled={busy || !!launchBlockedReason} title={launchBlockedReason ?? remoteLabel}
                    onClick={() => void handleExecute(false)}>
                    {executing ? t("common.loading") : t("remoteEnv.switchRemoteAction")}
                  </button>
                ) : <>
                {dirty && (
                  <button
                    type="button"
                    className="btn btn-outline"
                    onClick={() => void persistDraft()}
                    disabled={configBusy || (catalogEnabled && Boolean(modelsError))}
                  >
                    <Save size={15} />
                    {saving || checkingConfig
                      ? t("common.saving", "保存中...")
                      : t("common.save", "保存")}
                  </button>
                )}
                {mode === "account" && !localCliPreview && (
                  <button
                    type="button"
                    className="btn btn-outline"
                    onClick={() => void handleExecute(false)}
                    title={launchBlockedReason ?? undefined}
                    disabled={configBusy || !!launchBlockedReason || platformLaunch?.canLaunch === false}
                  >
                    {executing === "switch"
                      ? t("common.loading", "加载中...")
                      : t("codex.switch", "切换")}
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void handleExecute(mode !== "instance")}
                  title={launchBlockedReason ?? undefined}
                  disabled={configBusy || !!launchBlockedReason || platformLaunch?.canLaunch === false}
                >
                  {mode !== "instance" && <Play size={15} />}
                  {executing !== null
                    ? t("common.loading", "加载中...")
                    : localCliPreview ? t("common.cliQuickLaunch")
                    : mode === "account"
                      ? t("codex.launchPreview.switchAndStart")
                      : mode === "apiService"
                        ? t("codex.localAccess.activateAction", "启动 API 服务")
                        : t("codex.launchPreview.startInstance")}
                </button>
                </>}
              </div>
            </div>
          </div>
        </div>
      </div>

      {providerAccessModeDialogOpen && (
        <div className="modal-overlay codex-launch-preview-refresh-overlay">
          <div
            ref={accessModeDialog} tabIndex={-1}
            className="modal codex-launch-preview-mode-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="codex-launch-preview-mode-title"
          >
            <div className="modal-header">
              <h2 id="codex-launch-preview-mode-title">
                {t("codex.modelProviders.enableMode.label")}
              </h2>
              <button
                type="button"
                className="modal-close"
                onClick={() => setProviderAccessModeDialogOpen(false)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <p className="form-hint">
                {t(
                  "codex.launchPreview.accessModeDescription",
                  "选择该供应商的启动方式；不同方式在模型切换、OAuth 与生图转发上不同。",
                )}
              </p>
              <div className="codex-launch-preview-mode-list">
                {providerAccessModeOptions.filter((option) => providerAccessModes.includes(option.id)).map((option) => (
                  <button
                    key={option.id}
                    type="button"
                    className={`codex-launch-preview-mode-card ${
                      providerAccessMode === option.id ? "active" : ""
                    }`}
                    onClick={() => {
                      setProviderAccessMode(option.id);
                      setProviderAccessModeDialogOpen(false);
                    }}
                  >
                    <span className="codex-launch-preview-mode-card-head">
                      <span className="codex-launch-preview-mode-card-title">
                        {option.label}
                      </span>
                      {providerAccessMode === option.id && <Check size={15} />}
                    </span>
                    {isDeepSeekSubject ? (
                      <>
                        <span className="codex-launch-preview-mode-card-section">
                          <span className="codex-launch-preview-mode-card-label is-pros">
                            {t("codex.launchPreview.prosLabel", "优点：")}
                          </span>
                          <span className="codex-launch-preview-mode-card-pros">{option.pros}</span>
                        </span>
                        <span className="codex-launch-preview-mode-card-section">
                          <span className="codex-launch-preview-mode-card-label is-cons">
                            {t("codex.launchPreview.consLabel", "缺点：")}
                          </span>
                          <span className="codex-launch-preview-mode-card-cons">{option.cons}</span>
                        </span>
                      </>
                    ) : (
                      <span className="codex-launch-preview-mode-card-cons">{providerAccessHints[option.id]}</span>
                    )}
                  </button>
                ))}
              </div>
            </div>
          </div>
        </div>
      )}

      {imageGenModeSwitchOpen && (
        <div className="modal-overlay codex-launch-preview-refresh-overlay">
          <div
            ref={imageModeDialog} tabIndex={-1}
            className="modal codex-launch-preview-refresh-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="codex-launch-preview-imagegen-gateway-title"
          >
            <div className="modal-header">
              <h2 id="codex-launch-preview-imagegen-gateway-title">
                {t(
                  "codex.launchPreview.imageGenSwitchTitle",
                  "仅网关模式支持",
                )}
              </h2>
              <button
                type="button"
                className="modal-close"
                onClick={() => setImageGenModeSwitchOpen(false)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <p className="form-hint">
                {t(
                  "codex.launchPreview.imageGenSwitchDescription",
                  "启用生图需要先切换到「网关列出」模式，是否切换并勾选？",
                )}
              </p>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => setImageGenModeSwitchOpen(false)}
              >
                {t("codex.launchPreview.imageGenSwitchNo", "否")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => {
                  setProviderAccessMode(DEEPSEEK_ACCESS_MODE_GATEWAY);
                  setImageGenEnabled(true);
                  setImageGenModeSwitchOpen(false);
                  setImageGenPickerOpen(true);
                }}
              >
                {t("codex.launchPreview.imageGenSwitchYes", "是")}
              </button>
            </div>
          </div>
        </div>
      )}

      {imageGenPickerOpen && (
        <CodexImageAccountPickerModal
          accounts={accounts}
          selectedIds={imageGenAccountIds}
          selectedModels={imageGenAccountModels}
          imageGenerationModel={imageModelConfig.model}
          imageModelControl={imageModelConfig.control}
          contextLabel={
            accountPresentation?.displayName ||
            account?.email ||
            account?.id ||
            ""
          }
          onCancel={() => {
            setImageGenPickerOpen(false);
            if (imageGenAccountIds.length === 0) {
              setImageGenEnabled(false);
            }
          }}
          onConfirm={(ids, models) => {
            setImageGenPickerOpen(false);
            setImageGenAccountIds(ids);
            setImageGenAccountModels(models);
            setImageGenEnabled(ids.length > 0);
          }}
        />
      )}

      {manualRefreshResult && (
        <div className="modal-overlay codex-launch-preview-refresh-overlay">
          <div
            ref={refreshDialog} tabIndex={-1}
            className="modal codex-launch-preview-refresh-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="codex-launch-preview-refresh-title"
          >
            <div className="modal-header">
              <div className="codex-launch-preview-refresh-heading">
                <RefreshCw size={18} />
                <div>
                  <h2 id="codex-launch-preview-refresh-title">
                    {t("codex.launchPreview.forceRefreshTitle")}
                  </h2>
                  <p>
                    {manualRefreshResult.status === "running"
                      ? t("codex.launchPreview.forceRefreshRunning")
                      : manualRefreshResult.status === "success" || manualRefreshResult.status === "backing-up"
                        ? t("codex.launchPreview.forceRefreshSuccess")
                        : t("codex.launchPreview.forceRefreshDescription")}
                  </p>
                </div>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={closeManualRefreshResult}
                disabled={forceRefreshing}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body codex-launch-preview-refresh-body">
              {manualRefreshResult.status === "error" ? (
                <ModalErrorMessage message={manualRefreshResult.error} />
              ) : (
                <div className="codex-launch-preview-refresh-status success">
                  <Save size={16} />
                  <span>
                    {manualRefreshResult.status === "running"
                      ? t("codex.launchPreview.forceRefreshRunning")
                      : manualRefreshResult.status === "backing-up"
                        ? t("settings.transfer.backup.feedback.running")
                        : manualRefreshResult.backupPath
                          ? t("settings.transfer.backup.feedback.runSuccess", { path: manualRefreshResult.backupPath })
                          : t("codex.launchPreview.forceRefreshSuccess")}
                  </span>
                </div>
              )}
              {manualRefreshResult.cleanupError && (
                <ModalErrorMessage message={t("settings.transfer.backup.feedback.cleanupFailed", { error: manualRefreshResult.cleanupError })} />
              )}
              {manualRefreshResult.backupError && (
                <ModalErrorMessage message={t("settings.transfer.backup.feedback.runFailed", { error: manualRefreshResult.backupError })} />
              )}
            </div>
            <div className="modal-footer codex-launch-preview-refresh-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={closeManualRefreshResult}
                disabled={forceRefreshing}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-outline"
                onClick={() => void handleForceRefresh()}
                disabled={forceRefreshing}
              >
                {forceRefreshing
                  ? t("codex.launchPreview.forceRefreshRunning")
                  : t("codex.launchPreview.forceRefreshRetry", "重新检测")}
              </button>
              {manualRefreshResult.status === "error" && manualRefreshResult.requiresReauth && (
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void handleManualRefreshReauthorize()}
                >
                  {t("common.reauthorize", "重新授权")}
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      <CodexSessionVisibilityRepairModal
        open={repairOpen}
        repairKind={repairKind}
        initialInstanceId={instanceId}
        onClose={() => setRepairOpen(false)}
        onRepaired={(summary) => {
          setNotice(repairKind === "history"
            ? summary.message
            : t("codex.launchPreview.repairCompleted"));
        }}
      />

      {modelConfigOpen && (
        <div className="modal-overlay codex-launch-preview-model-config-overlay">
          <div ref={modelDialog} tabIndex={-1} role="dialog" aria-modal="true" aria-label={t("codex.modelManagement.title")} className="modal codex-launch-preview-model-config-modal">
            <div className="modal-header">
              <div>
                <h2>{t("codex.modelManagement.title", "模型管理")}</h2>
                <p>
                  {routingEnabledForSave && !catalogEnabled
                    ? t(
                        "codex.modelManagement.routingManagedHint",
                        "混合模型路由只在实例运行时临时使用这份模型目录，停止后自动恢复；它不会改动这里的开关状态。",
                      )
                    : previewSourceDescription}
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => closeModelConfig(false)}
                disabled={busy || checkingConfig}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <ModalErrorMessage
                message={modelConfigError || configErrorMessage || (catalogEnabled ? modelsError : null)}
                scrollKey={modelErrorScrollKey}
              />
              {mode === "apiService" && (
                <CodexVisibleModelPicker
                  models={[...serviceModelChoices.values()].map((model) => ({
                    id: model.model_id, name: model.display_name || model.model_id,
                  }))}
                  selectedIds={models.map((model) => model.model_id)}
                  disabled={configBusy}
                  onChange={(ids) => {
                    const next = ids.flatMap((id) => {
                      const model = serviceModelChoices.get(id);
                      return model ? [model] : [];
                    });
                    setModels(next);
                    if (!ids.some((id) => id === defaultModelId)) {
                      setDefaultModelId(next[0]?.model_id ?? null);
                    }
                    setNotice(null);
                    setModelConfigError(null);
                  }}
                />
              )}
              <CodexExperimentalModelEditor
                instanceId={instanceId}
                models={picker.models}
                defaultModelId={picker.defaultModelId}
                resetModels={loadedConfig?.experimental_model_catalog_reset_models}
                resetDefaultModelId={
                  loadedConfig?.experimental_model_catalog_reset_default_model_id ?? null
                }
                mode="inline"
                availableChannels={availableChannels}
                resolveModelSource={resolveModelSource}
                onChange={(nextModels) => {
                  if (routingEnabledForSave) {
                    setMixedCatalog((prev) => ({ ...(prev ?? picker), models: nextModels }));
                  } else setModels(nextModels);
                  setNotice(null);
                  setModelConfigError(null);
                }}
                onDefaultModelChange={(modelId) => {
                  if (routingEnabledForSave) {
                    setMixedCatalog((prev) => ({ ...(prev ?? picker), defaultModelId: modelId }));
                  } else setDefaultModelId(modelId);
                  setNotice(null);
                  setModelConfigError(null);
                }}
                onValidationChange={setModelsError}
                onModelRemoved={(removedId) => {
                  if (!routingEnabledForSave) return;
                  setRoutingRoutes((prevRoutes) =>
                    toggleRouteModelInRoutes(prevRoutes, removedId, accounts, "remove"),
                  );
                }}
                onModelAdded={(addedId, discoveredRouteId) => {
                  if (!routingEnabledForSave) return;
                  setRoutingRoutes((prevRoutes) =>
                    toggleRouteModelInRoutes(prevRoutes, addedId, accounts, "add", discoveredRouteId),
                  );
                }}
                disabled={configBusy}
              />
            </div>
            <div className="modal-footer">
              {catalogEnabled && (
                <button
                  type="button"
                  className="btn btn-outline"
                  onClick={() => void persistModelConfig(false)}
                  disabled={configBusy}
                >
                  {t("codex.modelManagement.disable", "关闭模型管理")}
                </button>
              )}
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => closeModelConfig(false)}
                disabled={busy || checkingConfig}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void persistModelConfig(true)}
                disabled={configBusy || (catalogEnabled && Boolean(modelsError))}
              >
                {t("codex.launchPreview.applyModelConfig")}
              </button>
            </div>
          </div>
        </div>
      )}

      {contextConfigOpen && (
        <div className="modal-overlay codex-launch-preview-model-config-overlay">
          <div ref={contextDialog} tabIndex={-1} role="dialog" aria-modal="true" aria-label={t("codex.contextOverride.title")} className="modal codex-launch-preview-context-config-modal">
            <div className="modal-header">
              <div>
                <h2>{t("codex.contextOverride.title", "上下文管理")}</h2>
                <p>{t("codex.contextOverride.dialogDescription")}</p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => closeContextConfig(false)}
                disabled={busy || contextConfigSaving}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <CodexContextOverrideEditor
                enabled={contextOverrideEnabled}
                contextWindow={contextWindowInput}
                compactLimit={compactLimitInput}
                disabled={configBusy}
                onChange={(value) => {
                  setContextConfigError(null);
                  setContextOverrideEnabled(value.enabled);
                  setContextWindowInput(value.contextWindow);
                  setCompactLimitInput(value.compactLimit);
                }}
              />
              <ModalErrorMessage message={contextConfigError || configErrorMessage} scrollKey={contextErrorScrollKey} />
              {configErrorMessage && (
                <div className="codex-launch-preview-config-status">
                  <span>{t("codex.launchPreview.contextReloadHint")}</span>
                  <button type="button" className="btn btn-secondary btn-sm"
                    disabled={busy || loading || checkingConfig || contextConfigSaving || contextConfigReloading}
                    onClick={() => void reloadContextConfig()}>
                    <RefreshCw size={14} className={contextConfigReloading ? "spin" : undefined} />
                    {t("codex.launchPreview.reloadConfig")}
                  </button>
                </div>
              )}
              {contextConfigReloading && (
                <div className="codex-launch-preview-config-status" role="status">
                  {t("codex.launchPreview.configRefreshing")}
                </div>
              )}
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => closeContextConfig(false)}
                disabled={busy || contextConfigSaving}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void applyContextConfig()}
                disabled={configBusy || contextConfigSaving}
              >
                {contextConfigSaving
                  ? t("common.saving", "保存中...")
                  : t("codex.contextOverride.apply", "应用上下文")}
              </button>
            </div>
          </div>
        </div>
      )}

    </>
  );
}
