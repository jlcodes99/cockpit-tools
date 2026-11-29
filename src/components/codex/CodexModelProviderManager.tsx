import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { previewDurableUiSetting } from '../../utils/durableUiSettings';
import { resolveOpenAIUsageConfig, isOpenAIOfficialUsageUrl, resolveAccountUsageBaseUrl } from "../../utils/openaiOfficialUsage";
import { useDialogSession } from "../../hooks/useDialogSession";
import { useCodexPelicanStore } from "../../stores/useCodexPelicanStore";
import { pelicanProviderTarget } from "./pelican/pelicanProviderModel";
import { isValidProviderApiKeyUrl } from "../../utils/codexProviderApiKeyUrl";
import { getCodexAccountQuotaError } from "../../utils/codexProxyRuntimeError";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { confirm as confirmDialog } from "@tauri-apps/plugin-dialog";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { MultiSelectFilterOption } from "../MultiSelectFilterDropdown";
import { useEscClose } from "../../hooks/useEscClose";
import type { CodexAccount } from "../../types/codex";
import type { InstanceProfile } from "../../types/instance";
import {
  CODEX_API_SERVICE_BIND_ID,
  CODEX_PROVIDER_GATEWAY_BIND_PREFIX,
  buildCodexProviderGatewayBindId,
} from "../../types/instance";
import type {
  CodexLocalAccessState,
} from "../../types/codexLocalAccess";
import {
  addCodexAccountWithApiKey,
  getCurrentCodexAccount,
  getCodexStoragePaths,
  listCodexAccounts,
  syncCodexApiKeyProviderAccounts,
  updateCodexAccountName,
  updateCodexApiKeyCredentials,
  updateCodexApiKeyBoundOAuthAccount,
} from "../../services/codexService";
import {
  CodexLaunchPreviewModal,
  DEFAULT_CODEX_INSTANCE_ID,
  type CodexLaunchPreviewAction,
  type CodexLaunchPreviewLaunchOptions,
  type CodexLaunchPreviewSummary,
} from "./CodexLaunchPreviewModal";
import {
  resolveCodexProviderBindAccountId,
} from "../../utils/codexDeepSeekAccess";
import {
  contextWindowDraftsFromRecord,
  parseContextWindowDrafts,
} from "../../utils/codexModelContextWindows";
import {
  getCodexLocalAccessState,
} from "../../services/codexLocalAccessService";
import {
  listInstances as listCodexInstances,
  openCodexInstanceConfigToml,
  openInstanceWindow as openCodexInstanceWindow,
  startInstance as startCodexInstance,
  switchInstanceAccount,
  updateInstance as updateCodexInstance,
} from "../../services/codexInstanceService";
import {
  addApiKeyToCodexModelProvider,
  cancelCodexModelProviderChatTest,
  countCodexModelProviderReferences,
  createCodexModelProvider,
  deleteCodexModelProvider,
  findCodexModelProviderAccountIds,
  invalidateCodexModelProviderCache,
  listCodexModelProviders,
  mergeCodexModelProviderApiKeysFromAccounts,
  normalizeCodexModelProviderBaseUrl,
  removeApiKeyFromCodexModelProvider,
  renameApiKeyOnCodexModelProvider,
  updateApiKeyOnCodexModelProvider,
  queryCodexModelProviderUsage,
  OPENAI_USAGE_CONFIG_CHANGED_EVENT,
  saveCodexModelProviderDetectedIntegrationType,
  testCodexModelProviderChatBatch,
  compareCodexModelProviderChatTestRecords,
  type CodexModelProvider,
  type CodexModelProviderApiKey,
  type CodexModelProviderChatTestProgressPayload,
  type CodexModelProviderChatTestRecord,
  type CodexModelProviderChatTestTarget,
  type CodexModelProviderUsageSummary,
  updateCodexModelProvider,
} from "../../services/codexModelProviderService";
import {
  CODEX_API_KEY_USAGE_REFRESHED_EVENT,
  readCodexApiKeyUsageCache,
} from "../../services/codexApiKeyUsageRefreshService";
import { useCodexRelayBalanceDisabled } from "../../hooks/useCodexRelayBalanceDisabled";
import { canShowCodexProviderBalance } from "../../utils/codexDeepSeekAccess";
import { customProviderUsageBinding, parseCustomProviderUsage, type CustomProviderUsage } from "../../utils/codexCustomProviderUsage";
import { formatModelProviderUsageMoney, isRelayBalanceDisabledError } from "../../services/modelProviderUsageService";
import { prefetchCodexLaunchModels } from "../../services/codexLaunchModelDiscovery";
import { useSponsorStore } from "../../stores/useSponsorStore";
import { useCodexAccountStore } from "../../stores/useCodexAccountStore";
import type { Sponsor } from "../../types/sponsor";
import {
  CODEX_API_PROVIDER_CUSTOM_ID,
  findCodexApiProviderPresetById,
  resolveCodexApiProviderPresetId,
  resolveOllamaLocalPlaceholderKey,
} from "../../utils/codexProviderPresets";
import {
  normalizeApiKeyFunOfficialUrl,
  resolveApiKeyFunWireApi,
} from "../../utils/apikeyFunLinks";
import {
  getCodexPlanFilterKey,
  isCodexApiKeyAccount,
} from "../../types/codex";
import { buildCodexAccountPresentation } from "../../presentation/platformAccountPresentation";
import {
  buildPaginationPageSizeStorageKey,
  usePagination,
} from "../../hooks/usePagination";
import {
  splitValidityFilterValues,
} from "../../utils/accountValidityFilter";
import {
  buildCodexPlanFilterOptions,
  createCodexPlanFilterCounts,
  incrementCodexPlanFilterCount,
} from "../../utils/codexAccountOverview";
import {
  resolveCodexProviderCapabilityProfile,
  type CodexProviderEnableModePreference,
  type CodexProviderWireApi,
} from "../../utils/codexProviderGateway";
import { emitAccountsChanged } from "../../utils/accountSyncEvents";
import {
  resolveCodexModelProviderAccountName,
  shouldSyncCodexModelProviderAccountName,
} from "../../utils/codexModelProviderAccountName";
import { resolveCodexModelProviderForApiKey } from "../../utils/codexModelProviderKeyConfig";
import { buildCodexModelProviderAccountSnapshot, findCodexAccountsReferencingModelProvider, resolveCodexModelProviderForAccount } from "../../utils/codexModelProviderAccountSync";
import { buildProviderModelVisionCapabilities } from "../../utils/codexModelProviderVision";
import { isImageGenerationModelId, selectProviderBatchTestModelId } from "../../utils/codexTestModel";
import { CodexModelProviderManagerView } from "./CodexModelProviderManagerView";
import { CodexModelProviderEditor } from "./CodexModelProviderEditor";


const DEFAULT_INSTANCE_ID = "__default__";
const OAUTH_BINDING_PAGE_SIZE_OPTIONS = [10, 20, 50] as const;
export type OAuthBindingSortBy = "account" | "created_at" | "last_used" | "plan";
type ProviderSortBy = "name" | "created_at" | "custom";

interface CodexModelProviderManagerProps {
  accounts: CodexAccount[];
  active?: boolean;
  initialProviders?: CodexModelProvider[];
  editingAccountId?: string | null;
  onAccountEditorClose?: () => void;
  onProvidersChanged?: (providers: CodexModelProvider[]) => void;
  onManageModelPresets?: () => void;
  /** 与账号总览共用同一套启动预览信息（供应商、模型列表、用量等）。 */
  resolveLaunchPreviewSummary?: (
    account: CodexAccount,
  ) => CodexLaunchPreviewSummary;
  /** 与账号总览共用同一套启动预览操作（刷新 Token、上下文、模型管理等）。 */
  resolveLaunchPreviewActions?: (
    account: CodexAccount,
  ) => CodexLaunchPreviewAction[];
  /** 启动预览里的 OAuth 绑定状态（仅 API Key 账号展示）。 */
  resolveBoundOAuthAccount?: (account: CodexAccount) => CodexAccount | null;
  onBindOAuth?: (account: CodexAccount) => void;
  onReauthorizeOAuth?: (account: CodexAccount) => void;
}

function maskApiKey(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return "";
  if (trimmed.length <= 8) return `${trimmed.slice(0, 2)}****`;
  return `${trimmed.slice(0, 4)}****${trimmed.slice(-4)}`;
}

function parseModelCatalogText(value: string): string[] {
  const seen = new Set<string>();
  const models: string[] = [];
  value
    .split(/[\n,]+/)
    .map((item) => item.trim())
    .filter(Boolean)
    .forEach((model) => {
      const key = model.toLowerCase();
      if (seen.has(key)) return;
      seen.add(key);
      models.push(model);
    });
  return models;
}

/** 表单里的逐模型识图开关状态（含显式关闭）。 */
function visionModelStatesFromCapabilities(
  capabilities?: Record<string, { supportsVision?: boolean }>,
): Record<string, boolean> {
  const states: Record<string, boolean> = {};
  if (!capabilities) return states;
  for (const [model, capability] of Object.entries(capabilities)) {
    const key = model.trim().toLowerCase();
    if (!key) continue;
    states[key] = capability.supportsVision === true;
  }
  return states;
}

function visionModelTextFromCapabilities(
  capabilities?: Record<string, { supportsVision?: boolean }>,
): string {
  if (!capabilities) return "";
  return Object.entries(capabilities)
    .filter(([, capability]) => capability.supportsVision === true)
    .map(([model]) => model)
    .sort()
    .join("\n");
}

function isSponsorProvider(
  provider: CodexModelProvider,
  sponsorTemplates: SponsorProviderTemplate[],
): boolean {
  if (provider.sourceTag) {
    return sponsorTemplates.some((template) => template.id === provider.sourceTag);
  }
  const normalizedBaseUrl = normalizeCodexModelProviderBaseUrl(provider.baseUrl);
  return sponsorTemplates.some(
    (template) =>
      normalizeCodexModelProviderBaseUrl(template.baseUrl) === normalizedBaseUrl,
  );
}

const CODEX_PROVIDER_CUSTOM_SORT_ORDER_KEY =
  "agtools.codex.modelProviders.custom_sort_order.v1";
const CODEX_PROVIDER_CUSTOM_SORT_ACTIVE_KEY =
  "agtools.codex.modelProviders.custom_sort_active.v1";
const PROVIDER_USAGE_CACHE_KEY = "agtools.codex.modelProviders.usage.cache.v1";

type ProviderUsageState = {
  loading: boolean;
  sourceBinding?: string;
  summary?: CodexModelProviderUsageSummary;
  error?: string;
  unavailable?: boolean;
  updatedAt?: number;
};

function readProviderUsageCache(): Record<string, ProviderUsageState> {
  try {
    const raw = localStorage.getItem(PROVIDER_USAGE_CACHE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== "object") return {};
    const next: Record<string, ProviderUsageState> = {};
    Object.entries(parsed).forEach(([providerId, value]) => {
      if (!value || typeof value !== "object") return;
      const item = value as {
        summary?: CodexModelProviderUsageSummary;
        sourceBinding?: string;
        error?: string;
        unavailable?: boolean;
        updatedAt?: number;
      };
      next[providerId] = {
        loading: false,
        summary: item.summary,
        sourceBinding: item.sourceBinding,
        error: typeof item.error === "string" ? item.error : undefined,
        unavailable: item.unavailable === true,
        updatedAt:
          typeof item.updatedAt === "number" && Number.isFinite(item.updatedAt)
            ? item.updatedAt
            : undefined,
      };
    });
    return next;
  } catch {
    return {};
  }
}

function writeProviderUsageCache(value: Record<string, ProviderUsageState>): void {
  try {
    localStorage.setItem(
      PROVIDER_USAGE_CACHE_KEY,
      JSON.stringify(
        Object.fromEntries(
          Object.entries(value).map(([providerId, item]) => [
            providerId,
            {
              summary: item.summary,
              sourceBinding: item.sourceBinding,
              error: item.error,
              unavailable: item.unavailable === true,
              updatedAt: item.updatedAt,
            },
          ]),
        ),
      ),
    );
  } catch {
    // ignore persistence failures
  }
}

function getAccountUsageForProviderApiKey(
  provider: CodexModelProvider,
  apiKey: CodexModelProviderApiKey,
  accounts: CodexAccount[],
): ProviderUsageState | null {
  const normalizedProviderBaseUrl = normalizeCodexModelProviderBaseUrl(
    provider.baseUrl,
  );
  if (!normalizedProviderBaseUrl || !apiKey.apiKey.trim()) return null;

  const matchedAccount = accounts.find(
    (account) =>
      isCodexApiKeyAccount(account) &&
      account.openai_api_key?.trim() === apiKey.apiKey.trim() &&
      normalizeCodexModelProviderBaseUrl(resolveAccountUsageBaseUrl(account)) ===
        normalizedProviderBaseUrl,
  );
  if (!matchedAccount) return null;

  const accountUsage = readCodexApiKeyUsageCache()[matchedAccount.id];
  if (!accountUsage) return null;
  if (isOpenAIOfficialUsageUrl(provider.baseUrl) && accountUsage.sourceBinding !== resolveOpenAIUsageConfig(provider, apiKey.apiKey)?.binding) return null;
  return {
    loading: false,
    summary: accountUsage.summary,
    sourceBinding: accountUsage.sourceBinding,
    error: accountUsage.error,
    unavailable: accountUsage.unavailable,
    updatedAt: accountUsage.updatedAt,
  };
}

function readCodexProviderCustomSortOrder(raw: string | null): string[] {
  try {
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is string =>
        typeof item === "string" && item.trim().length > 0,
    );
  } catch {
    return [];
  }
}

function saveProviderOrder(providerIds: string[]): void {
  previewDurableUiSetting(CODEX_PROVIDER_CUSTOM_SORT_ORDER_KEY, JSON.stringify(providerIds));
}

interface ProviderFormState {
  providerId: string | null;
  name: string;
  baseUrl: string;
  modelCatalogText: string;
  modelContextWindowsDraft: Record<string, string>;
  supportsVision: boolean;
  visionModelText: string;
  /** 已保存的显式值或用户操作；继承的默认值只用于显示。 */
  visionModelStates: Record<string, boolean>;
  visionRoutingModel: string;
  website: string;
  apiKeyUrl: string;
  wireApi: CodexProviderWireApi;
  authScheme: "x-api-key" | "bearer";
  supportsWebsockets: boolean;
  enableModePreference: CodexProviderEnableModePreference;
  integrationType: "sub2api" | "new_api" | "";
  customUsageText: string;
  newApiKeyName: string;
  newApiKey: string;
  newUsageApiKey: string;
}

interface EditingApiKeyState {
  providerId: string;
  apiKeyId: string;
  originalApiKey: string;
  apiKey: string;
  name: string;
}

const EMPTY_FORM: ProviderFormState = {
  providerId: null,
  name: "",
  baseUrl: "",
  modelCatalogText: "",
  modelContextWindowsDraft: {},
  supportsVision: false,
  visionModelText: "",
  visionModelStates: {},
  visionRoutingModel: "",
  website: "",
  apiKeyUrl: "",
  wireApi: "responses",
  authScheme: "x-api-key",
  supportsWebsockets: false,
  enableModePreference: "direct",
  integrationType: "",
  customUsageText: "",
  newApiKeyName: "",
  newApiKey: "",
  newUsageApiKey: "",
};

interface SponsorProviderTemplate {
  id: string;
  sponsor: Sponsor;
  name: string;
  baseUrl: string;
  modelCatalog: string[];
  supportsVision: boolean;
  website: string;
  apiKeyUrl: string;
  wireApi?: CodexProviderWireApi | null;
  integrationType?: "sub2api" | "new_api" | null;
}

interface ProviderPreviewPaths {
  providerStorePath: string;
  codexConfigPath: string;
  codexAuthPath: string;
}

type ProviderBatchTestStatus =
  | "pending"
  | "running"
  | "success"
  | "error"
  | "cancelled";
type ProviderBatchTestFilter = "all" | ProviderBatchTestStatus;

type ProviderBatchTestRecordView = CodexModelProviderChatTestRecord & {
  status: ProviderBatchTestStatus;
};

interface ProviderBatchTestSession {
  runId: string;
  total: number;
  completed: number;
  successCount: number;
  failureCount: number;
  running: boolean;
  cancelled: boolean;
  startedAt: number;
  records: ProviderBatchTestRecordView[];
  errorText?: string;
}

function resolveProviderApiKeyLabel(
  apiKey: CodexModelProviderApiKey,
  fallbackName: string,
  unnamedLabel: string,
): string {
  const name = apiKey.name?.trim();
  const label = name || fallbackName || unnamedLabel;
  return `${label}：${maskApiKey(apiKey.apiKey)}`;
}

const DEFAULT_PROVIDER_PREVIEW_PATHS: ProviderPreviewPaths = {
  providerStorePath: "codex_model_providers.json",
  codexConfigPath: "config.toml",
  codexAuthPath: "auth.json",
};

function resolveDefaultProviderWireApi(
  presetId?: string | null,
  templateWireApi?: CodexProviderWireApi | null,
): CodexProviderWireApi {
  if (templateWireApi === "chat_completions" || templateWireApi === "responses") {
    return templateWireApi;
  }
  if (presetId && resolveCodexProviderCapabilityProfile({ presetId, baseUrl: "", wireApi: null }).wireApi === "chat_completions") {
    return "chat_completions";
  }
  return "responses";
}

function resolveEnableModePreferenceForWireApi(
  wireApi: CodexProviderWireApi,
  _presetId?: string | null,
): CodexProviderEnableModePreference {
  if (wireApi === "chat_completions" || wireApi === "anthropic") return "gateway";
  return "direct";
}

function resolveGatewayModeByWireApi(
  wireApi?: CodexProviderWireApi | null,
  _presetId?: string | null,
): "direct" | "gateway" {
  if (wireApi === "chat_completions" || wireApi === "anthropic") return "gateway";
  return "direct";
}

function resolveProviderWireApi(provider: CodexModelProvider): CodexProviderWireApi {
  return resolveCodexProviderCapabilityProfile({
    presetId: resolveCodexApiProviderPresetId(provider.baseUrl),
    baseUrl: provider.baseUrl,
    wireApi: provider.wireApi,
  }).wireApi;
}

function formatDateTime(value: number): string {
  return new Date(value).toLocaleString();
}

function formatDurationMs(value?: number | null): string {
  if (value === null || value === undefined) return "-";
  if (value < 1000) return `${value}ms`;
  return `${(value / 1000).toFixed(value < 10000 ? 1 : 0)}s`;
}

function createProviderBatchTestRunId(): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
    return crypto.randomUUID();
  }
  return `provider-test-${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

function toProviderBatchTestRecordView(
  record: CodexModelProviderChatTestRecord,
): ProviderBatchTestRecordView {
  return {
    ...record,
    status: record.success ? "success" : "error",
  };
}

export function useCodexModelProviderManagerController({
  accounts,
  active = true,
  initialProviders,
  editingAccountId,
  onAccountEditorClose,
  onProvidersChanged,
  resolveLaunchPreviewSummary,
  resolveLaunchPreviewActions,
  resolveBoundOAuthAccount: resolveAccountBoundOAuthAccount,
  onBindOAuth,
  onReauthorizeOAuth,
}: CodexModelProviderManagerProps) {
  const { t } = useTranslation();
  const relayBalanceDisabled = useCodexRelayBalanceDisabled();
  const updateAccountInstanceAccess = useCodexAccountStore(
    (state) => state.updateAccountInstanceAccess,
  );
  const fetchAccounts = useCodexAccountStore((state) => state.fetchAccounts);
  const deleteAccounts = useCodexAccountStore((state) => state.deleteAccounts);
  const [deletingProviderIds, setDeletingProviderIds] = useState<Set<string>>(new Set());
  const deletingProviders = deletingProviderIds.size > 0;
  const providerDeletionRef = useRef(false);
  const sponsorModule = useSponsorStore((state) => state.state.sponsorModule);
  const fetchSponsorState = useSponsorStore((state) => state.fetchState);
  const [providers, setProviders] = useState<CodexModelProvider[]>(initialProviders ?? []);
  const [accountEditor, setAccountEditor] = useState<{ accountId: string; apiKeyId: string; syncModels: boolean } | null>(null);
  const [editorModelKeyId, setEditorModelKeyId] = useState<string | null>(null);
  const openedAccountEditorRef = useRef<string | null>(null);
  useEffect(() => { if (initialProviders) setProviders(initialProviders); }, [initialProviders]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<{
    text: string;
    tone: "success" | "error";
  } | null>(null);
  const [showModal, setShowModal] = useState(false);
  const [showQuickConfigModal, setShowQuickConfigModal] = useState(false);
  const [saving, setSaving] = useState(false);
  const [enablingProviderId, setEnablingProviderId] = useState<string | null>(
    null,
  );
  /** 与账号总览共用同一个 Codex 启动预览：供应商点启动时先落账号，再进这个弹框。 */
  const [providerLaunchPreview, setProviderLaunchPreview] = useState<{
    provider: CodexModelProvider;
    account: CodexAccount;
    instanceId: string;
    instanceName: string;
  } | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [form, setForm] = useState<ProviderFormState>(EMPTY_FORM);
  const [currentAccount, setCurrentAccount] = useState<CodexAccount | null>(
    null,
  );
  const [codexInstances, setCodexInstances] = useState<InstanceProfile[]>([]);
  const [openingInstanceId, setOpeningInstanceId] = useState<string | null>(null);
  const [recheckInstanceOnFocus, setRecheckInstanceOnFocus] = useState(false);
  const [localAccessState, setLocalAccessState] =
    useState<CodexLocalAccessState | null>(null);
  const [lastEnabledProviderId, setLastEnabledProviderId] = useState<
    string | null
  >(null);
  const [previewPaths, setPreviewPaths] = useState<ProviderPreviewPaths>(
    DEFAULT_PROVIDER_PREVIEW_PATHS,
  );
  const [selectedPresetId, setSelectedPresetId] = useState<string>(
    CODEX_API_PROVIDER_CUSTOM_ID,
  );
  const [selectedSponsorTemplateId, setSelectedSponsorTemplateId] = useState<string | null>(null);
  const [providerUsageMap, setProviderUsageMap] = useState<
    Record<string, ProviderUsageState>
  >(() => readProviderUsageCache());
  const [providerUsageRefreshingAll, setProviderUsageRefreshingAll] =
    useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [providerDetailId, setProviderDetailId] = useState<string | null>(null);
  const [selectedProviderApiKeyMap, setSelectedProviderApiKeyMap] = useState<
    Record<string, string>
  >({});
  const [apiKeyPickerProviderId, setApiKeyPickerProviderId] = useState<
    string | null
  >(null);
  const [instancePickerProviderId, setInstancePickerProviderId] = useState<
    string | null
  >(null);
  const [pickerSearchQuery, setPickerSearchQuery] = useState("");
  const [providerOauthPickerId, setProviderOauthPickerId] = useState<string | null>(
    null,
  );
  const [providerOauthSaving, setProviderOauthSaving] = useState(false);
  const [providerOauthError, setProviderOauthError] = useState("");
  const [providerOauthSelectedAccountId, setProviderOauthSelectedAccountId] =
    useState("");
  const [providerOauthSearchQuery, setProviderOauthSearchQuery] = useState("");
  const [providerOauthFilterTypes, setProviderOauthFilterTypes] = useState<
    string[]
  >([]);
  const [providerOauthTagFilter, setProviderOauthTagFilter] = useState<string[]>(
    [],
  );
  const [providerOauthSortBy, setProviderOauthSortBy] =
    useState<OAuthBindingSortBy>("last_used");
  const [providerOauthSortDirection, setProviderOauthSortDirection] = useState<
    "asc" | "desc"
  >("desc");
  const [oauthAccounts, setOauthAccounts] = useState<CodexAccount[]>([]);
  const [selectedProviderIds, setSelectedProviderIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [providerViewMode, setProviderViewMode] = useState<"grid" | "compact">(
    "grid",
  );
  const [regularProviderSort, setRegularProviderSort] = useState<Exclude<ProviderSortBy, "custom">>("created_at");
  const customSortActive = useDurableUiSetting(CODEX_PROVIDER_CUSTOM_SORT_ACTIVE_KEY) === "1";
  const providerSortBy: ProviderSortBy = customSortActive ? "custom" : regularProviderSort;
  const [providerSortDirection, setProviderSortDirection] = useState<"asc" | "desc">("asc");
  const [providerTestOrder, setProviderTestOrder] = useState<Map<string, number> | null>(null);
  const storedProviderOrder = useDurableUiSetting(CODEX_PROVIDER_CUSTOM_SORT_ORDER_KEY);
  const [dragOrder, setDragOrder] = useState<string[] | null>(null);
  const dragOrderRef = useRef<string[] | null>(null);
  const providerCustomSortOrder = useMemo(() => {
    const available = new Set(providers.map(provider => provider.id));
    const saved = dragOrder ?? readCodexProviderCustomSortOrder(storedProviderOrder);
    return [...new Set([...saved.filter(id => available.has(id)), ...available])];
  }, [providers, storedProviderOrder, dragOrder]);
  const [showProviderCustomSortModal, setShowProviderCustomSortModal] =
    useState(false);
  const [
    draggedProviderCustomSortId,
    setDraggedProviderCustomSortId,
  ] = useState<string | null>(null);
  const [
    providerCustomSortDropTargetId,
    setProviderCustomSortDropTargetId,
  ] = useState<string | null>(null);
  const [providerNameFilter, setProviderNameFilter] = useState<
    string[]
  >([]);
  const [batchTestModalOpen, setBatchTestModalOpen] = useState(false);
  const [batchTestStep, setBatchTestStep] = useState<"select" | "results">("select");
  const [batchTestSearchQuery, setBatchTestSearchQuery] = useState("");
  const [batchTestSelectedProviderIds, setBatchTestSelectedProviderIds] =
    useState<Set<string>>(() => new Set());
  const [batchTestSession, setBatchTestSession] =
    useState<ProviderBatchTestSession | null>(null);
  const [batchTestFilter, setBatchTestFilter] =
    useState<ProviderBatchTestFilter>("all");
  const [batchTestError, setBatchTestError] = useState<string | null>(null);
  const [batchTestDeleting, setBatchTestDeleting] = useState(false);
  const [batchTestCancelling, setBatchTestCancelling] = useState(false);
  const [batchTestResultSelectedProviderIds, setBatchTestResultSelectedProviderIds] =
    useState<Set<string>>(() => new Set());
  /** Empty string = auto-pick per provider catalog / discovery. */
  const [batchTestModelId, setBatchTestModelId] = useState("");
  const [batchTestModelCustom, setBatchTestModelCustom] = useState("");
  const [existingApiKeySearchQuery, setExistingApiKeySearchQuery] =
    useState("");
  const [editingApiKey, setEditingApiKey] = useState<EditingApiKeyState | null>(
    null,
  );
  const cancelledBatchTestRunIdsRef = useRef<Set<string>>(new Set());
  const latestBatchTestRunIdRef = useRef<string | null>(null);

  const sponsorProviderTemplates = useMemo<SponsorProviderTemplate[]>(() => {
    const sponsors = sponsorModule?.sponsors ?? [];
    const templates: SponsorProviderTemplate[] = [];
    for (const sponsor of sponsors) {
      const integration = sponsor.integration;
      if (
        !integration?.enabled ||
        !integration.quickConfigure ||
        !integration.baseUrl?.trim()
      ) {
        continue;
      }
      templates.push({
        id: `relay:${sponsor.id}`,
        sponsor,
        name: sponsor.name,
        baseUrl: integration.baseUrl.trim(),
        modelCatalog: integration.models ?? [],
        supportsVision: integration.supportsVision === true,
        website: normalizeApiKeyFunOfficialUrl(integration.website || sponsor.url),
        apiKeyUrl: normalizeApiKeyFunOfficialUrl(integration.apiKeyUrl || sponsor.url),
        wireApi: resolveApiKeyFunWireApi(
          integration.baseUrl,
          integration.wireApi ?? null,
        ),
        integrationType: integration.type ?? null,
      });
    }
    return templates.sort((a, b) => {
      const priority = a.sponsor.priority - b.sponsor.priority;
      if (priority !== 0) return priority;
      return a.name.localeCompare(b.name);
    });
  }, [sponsorModule?.sponsors]);

  const providerCustomSortOrderIndex = useMemo(() => {
    const map = new Map<string, number>();
    providerCustomSortOrder.forEach((providerId, index) => {
      map.set(providerId, index);
    });
    return map;
  }, [providerCustomSortOrder]);

  const filteredProviders = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    let result = providers.filter((provider) => {
      const haystack = [
        provider.name,
        provider.baseUrl,
        provider.website || "",
        provider.apiKeyUrl || "",
      ]
        .join(" ")
        .toLowerCase();
      return !query || haystack.includes(query);
    });
    if (providerNameFilter.length > 0) {
      const filterSet = new Set(providerNameFilter);
      result = result.filter((provider) =>
        filterSet.has(provider.name.trim().toLowerCase()),
      );
    }
    result = [...result].sort((a, b) => {
      if (providerTestOrder) {
        const testOrder = (providerTestOrder.get(a.id) ?? Number.MAX_SAFE_INTEGER)
          - (providerTestOrder.get(b.id) ?? Number.MAX_SAFE_INTEGER);
        if (testOrder !== 0) return testOrder;
      }
      if (providerSortBy === "custom") {
        const aIndex =
          providerCustomSortOrderIndex.get(a.id) ?? Number.MAX_SAFE_INTEGER;
        const bIndex =
          providerCustomSortOrderIndex.get(b.id) ?? Number.MAX_SAFE_INTEGER;
        if (aIndex !== bIndex) {
          return aIndex - bIndex;
        }
        const createdDiff = (b.createdAt || 0) - (a.createdAt || 0);
        if (createdDiff !== 0) return createdDiff;
        return a.name.localeCompare(b.name);
      }
      const direction = providerSortDirection === "asc" ? 1 : -1;
      if (providerSortBy === "created_at") {
        return direction * ((a.createdAt || 0) - (b.createdAt || 0));
      }
      return direction * a.name.localeCompare(b.name);
    });
    return result;
  }, [
    providers,
    providerNameFilter,
    providerCustomSortOrderIndex,
    providerSortBy,
    providerSortDirection,
    providerTestOrder,
    searchQuery,
  ]);

  const providerFilterOptions = useMemo<MultiSelectFilterOption[]>(
    () => {
      const counts = new Map<string, { label: string; count: number }>();
      providers.forEach((provider) => {
        const label = provider.name.trim() || t("common.unknown", "未知");
        const value = label.toLowerCase();
        const previous = counts.get(value);
        counts.set(value, {
          label: previous?.label ?? label,
          count: (previous?.count ?? 0) + 1,
        });
      });
      return [...counts.entries()]
        .map(([value, item]) => ({
          value,
          label: item.label,
          count: item.count,
        }))
        .sort((a, b) => a.label.localeCompare(b.label));
    },
    [providers, t],
  );

  const filteredProviderIds = useMemo(
    () => filteredProviders.map((item) => item.id),
    [filteredProviders],
  );
  const isProviderCustomSortActive = providerSortBy === "custom";
  const providerCustomSortProviders = useMemo(() => {
    const providerMap = new Map(
      providers.map((provider) => [provider.id, provider]),
    );
    const result: CodexModelProvider[] = [];
    const seen = new Set<string>();

    providerCustomSortOrder.forEach((providerId) => {
      const provider = providerMap.get(providerId);
      if (!provider || seen.has(providerId)) return;
      result.push(provider);
      seen.add(providerId);
    });

    providers.forEach((provider) => {
      if (seen.has(provider.id)) return;
      result.push(provider);
      seen.add(provider.id);
    });

    return result;
  }, [providerCustomSortOrder, providers]);
  const providerCustomSortProviderIds = useMemo(
    () => providerCustomSortProviders.map((provider) => provider.id),
    [providerCustomSortProviders],
  );
  const moveProviderCustomSortProvider = useCallback(
    (providerId: string, direction: "up" | "down") => {
      const currentIndex = providerCustomSortProviderIds.indexOf(providerId);
      if (currentIndex < 0) return;
      const targetIndex =
        direction === "up" ? currentIndex - 1 : currentIndex + 1;
      if (
        targetIndex < 0 ||
        targetIndex >= providerCustomSortProviderIds.length
      ) {
        return;
      }
      const next = [...providerCustomSortProviderIds];
      const [moved] = next.splice(currentIndex, 1);
      next.splice(targetIndex, 0, moved);
      saveProviderOrder(next);
    },
    [providerCustomSortProviderIds],
  );
  const stopProviderCustomSortDragging = useCallback(() => {
    const order = dragOrderRef.current;
    if (order) {
      dragOrderRef.current = null;
      saveProviderOrder(order);
      setDragOrder(null);
    }
    setDraggedProviderCustomSortId(null);
    setProviderCustomSortDropTargetId(null);
  }, []);
  const handleProviderCustomSortDragStart = useCallback(
    (event: ReactMouseEvent, providerId: string) => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      setDraggedProviderCustomSortId(providerId);
      setProviderCustomSortDropTargetId(null);
    },
    [],
  );
  const handleProviderCustomSortDragMove = useCallback(
    (targetProviderId: string) => {
      if (!draggedProviderCustomSortId) return;
      if (draggedProviderCustomSortId === targetProviderId) {
        setProviderCustomSortDropTargetId(null);
        return;
      }
      const fromIndex = providerCustomSortProviderIds.indexOf(
        draggedProviderCustomSortId,
      );
      const toIndex = providerCustomSortProviderIds.indexOf(targetProviderId);
      if (fromIndex < 0 || toIndex < 0) return;
      setProviderCustomSortDropTargetId(targetProviderId);
      const next = [...providerCustomSortProviderIds];
      const [moved] = next.splice(fromIndex, 1);
      next.splice(toIndex, 0, moved);
      dragOrderRef.current = next;
      setDragOrder(next);
    },
    [draggedProviderCustomSortId, providerCustomSortProviderIds],
  );
  const resetProviderCustomSortOrder = useCallback(() => {
    saveProviderOrder(providers.map((provider) => provider.id));
  }, [providers]);
  const handleProviderSortByChange = useCallback((value: string) => {
    if (value === "test_result") return;
    setProviderTestOrder(null);
    const nextSortBy: ProviderSortBy =
      value === "custom" || value === "name" || value === "created_at"
        ? value
        : "created_at";
    const custom = nextSortBy === "custom";
    if (!custom) setRegularProviderSort(nextSortBy);
    if (custom !== customSortActive) {
      previewDurableUiSetting(CODEX_PROVIDER_CUSTOM_SORT_ACTIVE_KEY, custom ? "1" : "0");
    }
    if (nextSortBy === "custom") {
      setShowProviderCustomSortModal(true);
    }
  }, [customSortActive]);
  const isAllProvidersSelected = useMemo(
    () =>
      filteredProviderIds.length > 0 &&
      filteredProviderIds.every((id) => selectedProviderIds.has(id)),
    [filteredProviderIds, selectedProviderIds],
  );

  const reloadProviders = useCallback(async (mergeAccounts = true) => {
    setLoading(true);
    setError(null);
    try {
      const loaded = await listCodexModelProviders();
      setProviders(loaded);
      setLoading(false);
      onProvidersChanged?.(loaded);
      if (mergeAccounts) {
        const next = await mergeCodexModelProviderApiKeysFromAccounts(accounts);
        setProviders(next);
        onProvidersChanged?.(next);
      }
    } catch (err) {
      setError(
        t("codex.modelProviders.loadFailed", {
          defaultValue: "加载模型供应商失败：{{error}}",
          error: String(err),
        }),
      );
    } finally {
      setLoading(false);
    }
  }, [accounts, onProvidersChanged, t]);

  const deleteProvidersAndAccounts = useCallback(async (
    targets: CodexModelProvider[],
    accountIds: string[],
  ) => {
    if (providerDeletionRef.current) return false;
    providerDeletionRef.current = true;
    setDeletingProviderIds(new Set(targets.map(provider => provider.id)));
    try {
      if (accountIds.length > 0) await deleteAccounts(accountIds);
      for (const provider of targets) await deleteCodexModelProvider(provider.id);
      await reloadProviders(false);
      return true;
    } finally {
      providerDeletionRef.current = false;
      setDeletingProviderIds(new Set());
    }
  }, [deleteAccounts, reloadProviders]);

  const reloadCurrentAccount = useCallback(async () => {
    try {
      setCurrentAccount(await getCurrentCodexAccount());
    } catch {
      setCurrentAccount(null);
    }
  }, []);

  const reloadLocalAccessState = useCallback(async () => {
    try {
      setLocalAccessState(await getCodexLocalAccessState());
    } catch {
      setLocalAccessState(null);
    }
  }, []);

  const reloadCodexInstances = useCallback(async () => {
    try {
      const next = await listCodexInstances();
      setCodexInstances(next);
    } catch {
      setCodexInstances([]);
    }
  }, []);

  useEffect(() => {
    if (!recheckInstanceOnFocus) return;
    const recheck = () => {
      setRecheckInstanceOnFocus(false);
      void reloadCodexInstances();
    };
    window.addEventListener("focus", recheck, { once: true });
    return () => window.removeEventListener("focus", recheck);
  }, [recheckInstanceOnFocus, reloadCodexInstances]);

  useEffect(() => {
    if (!active && !editingAccountId) return;
    invalidateCodexModelProviderCache();
    void reloadProviders(active);
    void reloadCurrentAccount();
    void reloadLocalAccessState();
    void reloadCodexInstances();
    void fetchSponsorState();
    void listCodexAccounts()
      .then((items) => setOauthAccounts(items.filter((item) => item.auth_mode !== "apikey")))
      .catch(() => setOauthAccounts([]));
  }, [
    active,
    editingAccountId,
    fetchSponsorState,
    reloadProviders,
    reloadCurrentAccount,
    reloadLocalAccessState,
    reloadCodexInstances,
  ]);

  useEffect(() => {
    const handleSponsorRoutesUpdated = () => {
      invalidateCodexModelProviderCache();
      void reloadProviders();
    };
    window.addEventListener("sponsor-routes-updated", handleSponsorRoutesUpdated);
    return () => {
      window.removeEventListener("sponsor-routes-updated", handleSponsorRoutesUpdated);
    };
  }, [reloadProviders]);

  useEffect(() => {
    writeProviderUsageCache(providerUsageMap);
  }, [providerUsageMap]);

  useEffect(() => {
    if (!showProviderCustomSortModal || !draggedProviderCustomSortId) return;
    window.addEventListener("mouseup", stopProviderCustomSortDragging);
    return () => window.removeEventListener("mouseup", stopProviderCustomSortDragging);
  }, [draggedProviderCustomSortId, showProviderCustomSortModal, stopProviderCustomSortDragging]);

  useEffect(() => {
    if (!showProviderCustomSortModal) stopProviderCustomSortDragging();
  }, [showProviderCustomSortModal, stopProviderCustomSortDragging]);

  useEffect(() => {
    let cancelled = false;

    void (async () => {
      try {
        const paths = await getCodexStoragePaths();
        if (cancelled) return;
        setPreviewPaths({
          providerStorePath: paths.providerStorePath,
          codexConfigPath: paths.configPath,
          codexAuthPath: paths.authPath,
        });
      } catch {
        // Keep file names until the backend can report the actual configured paths.
      }
    })();

    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let unlisten: UnlistenFn | undefined;

    void listen<CodexModelProviderChatTestProgressPayload>(
      "codex://model-provider-test-progress",
      (event) => {
        const payload = event.payload;
        setBatchTestSession((current) => {
          if (!current || current.runId !== payload.runId) return current;
          const cancellationRequested = cancelledBatchTestRunIdsRef.current.has(
            payload.runId,
          );
          const batchCancelled = payload.phase === "batch_cancelled";
          if (cancellationRequested && !batchCancelled) return current;

          const nextRecords = current.records.map((record) => {
            if (
              batchCancelled &&
              (record.status === "pending" || record.status === "running")
            ) {
              return {
                ...record,
                status: "cancelled" as ProviderBatchTestStatus,
              };
            }
            if (
              payload.phase === "provider_started" &&
              record.providerId === payload.currentProviderId
            ) {
              return { ...record, status: "running" as ProviderBatchTestStatus };
            }
            if (
              payload.phase === "provider_completed" &&
              payload.item &&
              record.providerId === payload.item.providerId
            ) {
              return toProviderBatchTestRecordView(payload.item);
            }
            if (
              payload.phase === "provider_started" &&
              record.status === "running" &&
              record.providerId !== payload.currentProviderId
            ) {
              return { ...record, status: "pending" as ProviderBatchTestStatus };
            }
            return record;
          });

          return {
            ...current,
            total: payload.total,
            completed: payload.completed,
            successCount: payload.successCount,
            failureCount: payload.failureCount,
            running: payload.running,
            cancelled: current.cancelled || batchCancelled,
            records: nextRecords,
          };
        });
      },
    ).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (unlisten) {
        unlisten();
      }
    };
  }, []);

  const providerReferenceMap = useMemo(() => {
    const map = new Map<string, number>();
    providers.forEach((provider) => {
      map.set(
        provider.id,
        countCodexModelProviderReferences(provider, accounts),
      );
    });
    return map;
  }, [accounts, providers]);

  const instanceSortField = useDurableUiSetting("agtools.codex.instances.sort_field") === "lastLaunchedAt"
    ? "lastLaunchedAt" : "createdAt";
  const instanceSortDirection = useDurableUiSetting("agtools.codex.instances.sort_direction") === "desc" ? "desc" : "asc";
  const displayInstances = useMemo(() => {
    const source =
      codexInstances.length > 0
        ? codexInstances
        : [
            {
              id: DEFAULT_INSTANCE_ID,
              name: "",
              userDataDir: "",
              extraArgs: "",
              createdAt: 0,
              running: false,
              isDefault: true,
            } as InstanceProfile,
          ];
    return [...source].sort((a, b) => {
      if (a.isDefault && !b.isDefault) return -1;
      if (!a.isDefault && b.isDefault) return 1;
      const av =
        instanceSortField === "createdAt"
          ? a.createdAt || 0
          : a.lastLaunchedAt || 0;
      const bv =
        instanceSortField === "createdAt"
          ? b.createdAt || 0
          : b.lastLaunchedAt || 0;
      return instanceSortDirection === "asc" ? av - bv : bv - av;
    });
  }, [codexInstances, instanceSortField, instanceSortDirection]);

  const resolveInstanceById = useCallback(
    (instanceId: string): InstanceProfile | null =>
      displayInstances.find((item) => item.id === instanceId) ??
      displayInstances.find((item) => item.id === DEFAULT_INSTANCE_ID) ??
      null,
    [displayInstances],
  );

  const getProviderInstanceId = useCallback(
    (provider: CodexModelProvider): string => {
      const selected = provider.boundInstanceId ?? DEFAULT_INSTANCE_ID;
      return resolveInstanceById(selected)?.id ?? DEFAULT_INSTANCE_ID;
    },
    [resolveInstanceById],
  );

  const getSelectedProviderApiKey = useCallback(
    (provider: CodexModelProvider): CodexModelProviderApiKey | null => {
      const selectedId = selectedProviderApiKeyMap[provider.id];
      if (selectedId) {
        const matched = provider.apiKeys.find((item) => item.id === selectedId);
        if (matched) return matched;
      }
      return provider.apiKeys[0] ?? null;
    },
    [selectedProviderApiKeyMap],
  );

  const syncProviderUsageFromAccountCache = useCallback(() => {
    setProviderUsageMap((previous) => {
      let changed = false;
      const next = { ...previous };

      for (const provider of providers) {
        const apiKey = getSelectedProviderApiKey(provider);
        if (!apiKey) continue;
        const accountUsage = getAccountUsageForProviderApiKey(
          provider,
          apiKey,
          accounts,
        );
        if (!accountUsage) continue;

        const existing = previous[provider.id];
        if ((existing?.updatedAt ?? 0) > (accountUsage.updatedAt ?? 0)) {
          continue;
        }
        if (
          existing?.summary === accountUsage.summary &&
          existing?.error === accountUsage.error &&
          existing?.unavailable === accountUsage.unavailable &&
          existing?.updatedAt === accountUsage.updatedAt
        ) {
          continue;
        }
        next[provider.id] = accountUsage;
        changed = true;
      }

      return changed ? next : previous;
    });
  }, [accounts, getSelectedProviderApiKey, providers]);

  useEffect(() => {
    syncProviderUsageFromAccountCache();
    window.addEventListener(
      CODEX_API_KEY_USAGE_REFRESHED_EVENT,
      syncProviderUsageFromAccountCache,
    );
    return () =>
      window.removeEventListener(
        CODEX_API_KEY_USAGE_REFRESHED_EVENT,
        syncProviderUsageFromAccountCache,
      );
  }, [syncProviderUsageFromAccountCache]);

  const providerBatchTestVisibleProviders = useMemo(() => {
    const query = batchTestSearchQuery.trim().toLowerCase();
    if (!query) return filteredProviders;
    return filteredProviders.filter((provider) =>
      [provider.name, provider.baseUrl, provider.website ?? "", provider.apiKeyUrl ?? ""]
        .join(" ")
        .toLowerCase()
        .includes(query),
    );
  }, [batchTestSearchQuery, filteredProviders]);

  const providerBatchTestSelectableIds = useMemo(
    () =>
      providerBatchTestVisibleProviders
        .filter((provider) => !!getSelectedProviderApiKey(provider))
        .map((provider) => provider.id),
    [getSelectedProviderApiKey, providerBatchTestVisibleProviders],
  );

  const isAllBatchTestProvidersSelected = useMemo(
    () =>
      providerBatchTestSelectableIds.length > 0 &&
      providerBatchTestSelectableIds.every((id) => batchTestSelectedProviderIds.has(id)),
    [batchTestSelectedProviderIds, providerBatchTestSelectableIds],
  );

  const batchTestSelectedCount = useMemo(
    () =>
      providers.filter(
        (provider) =>
          batchTestSelectedProviderIds.has(provider.id) &&
          !!getSelectedProviderApiKey(provider),
      ).length,
    [batchTestSelectedProviderIds, getSelectedProviderApiKey, providers],
  );

  const batchTestModelOptions = useMemo(() => {
    const seen = new Set<string>();
    const models: string[] = [];
    for (const provider of providers) {
      if (!batchTestSelectedProviderIds.has(provider.id)) continue;
      const effective = resolveCodexModelProviderForApiKey(provider, getSelectedProviderApiKey(provider)?.apiKey);
      for (const raw of effective.modelCatalog ?? []) {
        const model = raw.trim();
        if (!model || isImageGenerationModelId(model)) continue;
        const key = model.toLowerCase();
        if (seen.has(key)) continue;
        seen.add(key);
        models.push(model);
      }
    }
    models.sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
    return [
      {
        value: "",
        label: t(
          "codex.modelProviders.batchTest.modelAuto",
          "自动选择（按目录/探测）",
        ),
      },
      ...models.map((model) => ({ value: model, label: model })),
      {
        value: "__custom__",
        label: t("codex.modelProviders.batchTest.modelCustom", "自定义模型…"),
      },
    ];
  }, [batchTestSelectedProviderIds, providers, t, getSelectedProviderApiKey]);

  const resolvedBatchTestModel = useMemo(() => {
    if (batchTestModelId === "__custom__") {
      return batchTestModelCustom.trim() || null;
    }
    const trimmed = batchTestModelId.trim();
    return trimmed || null;
  }, [batchTestModelCustom, batchTestModelId]);

  const openProviderPelican = useCallback(() => {
    const source = selectedProviderIds.size > 0
      ? filteredProviders.filter((provider) => selectedProviderIds.has(provider.id)) : filteredProviders;
    useCodexPelicanStore.getState().openProviders(source.flatMap((provider) => {
      const target = pelicanProviderTarget(provider, getSelectedProviderApiKey(provider)?.id);
      return target ? [target] : [];
    }));
  }, [filteredProviders, selectedProviderIds, getSelectedProviderApiKey]);

  const openBatchTestModal = useCallback((provider?: CodexModelProvider) => {
    if (batchTestSession?.running) {
      setBatchTestModalOpen(true);
      return;
    }
    const defaultSource =
      provider ? [provider] : selectedProviderIds.size > 0
        ? filteredProviders.filter((provider) => selectedProviderIds.has(provider.id))
        : filteredProviders;
    const initialIds = defaultSource
      .filter((provider) => !!getSelectedProviderApiKey(provider))
      .map((provider) => provider.id);
    setBatchTestSelectedProviderIds(new Set(initialIds));
    setBatchTestResultSelectedProviderIds(new Set());
    setBatchTestSearchQuery("");
    setBatchTestFilter("all");
    setBatchTestModelId("");
    setBatchTestModelCustom("");
    setBatchTestError(null);
    setBatchTestCancelling(false);
    setBatchTestSession(null);
    setBatchTestStep("select");
    setBatchTestModalOpen(true);
  }, [batchTestSession?.running, filteredProviders, getSelectedProviderApiKey, selectedProviderIds]);

  const markBatchTestCancelled = useCallback((runId: string) => {
    setBatchTestSession((current) => {
      if (!current || current.runId !== runId) return current;
      const records = current.records.map((record) =>
        record.status === "pending" || record.status === "running"
          ? { ...record, status: "cancelled" as ProviderBatchTestStatus }
          : record,
      );
      return {
        ...current,
        completed: records.filter(
          (record) => record.status === "success" || record.status === "error",
        ).length,
        running: false,
        cancelled: true,
        records,
      };
    });
  }, []);

  const requestBatchTestCancellation = useCallback(
    async (runId: string) => {
      if (cancelledBatchTestRunIdsRef.current.has(runId)) return;
      cancelledBatchTestRunIdsRef.current.add(runId);
      setBatchTestCancelling(true);
      try {
        const accepted = await cancelCodexModelProviderChatTest(runId);
        if (accepted) {
          markBatchTestCancelled(runId);
        } else {
          cancelledBatchTestRunIdsRef.current.delete(runId);
        }
      } catch (err) {
        cancelledBatchTestRunIdsRef.current.delete(runId);
        setBatchTestError(String(err));
      } finally {
        setBatchTestCancelling(false);
      }
    },
    [markBatchTestCancelled],
  );

  const closeBatchTestModal = useCallback(() => {
    const runId = batchTestSession?.running ? batchTestSession.runId : null;
    if (runId) {
      void requestBatchTestCancellation(runId);
    }
    setBatchTestModalOpen(false);
    setBatchTestError(null);
  }, [batchTestSession?.runId, batchTestSession?.running, requestBatchTestCancellation]);

  useEscClose(batchTestModalOpen, closeBatchTestModal);

  const toggleBatchTestProvider = useCallback((providerId: string) => {
    setBatchTestSelectedProviderIds((previous) => {
      const next = new Set(previous);
      if (next.has(providerId)) {
        next.delete(providerId);
      } else {
        next.add(providerId);
      }
      return next;
    });
  }, []);

  const toggleAllVisibleBatchTestProviders = useCallback(() => {
    setBatchTestSelectedProviderIds((previous) => {
      const next = new Set(previous);
      const allSelected =
        providerBatchTestSelectableIds.length > 0 &&
        providerBatchTestSelectableIds.every((id) => next.has(id));
      providerBatchTestSelectableIds.forEach((id) => {
        if (allSelected) {
          next.delete(id);
        } else {
          next.add(id);
        }
      });
      return next;
    });
  }, [providerBatchTestSelectableIds]);

  const buildBatchTestTarget = useCallback(
    (provider: CodexModelProvider): CodexModelProviderChatTestTarget | null => {
      const apiKey = getSelectedProviderApiKey(provider);
      if (!apiKey) return null;
      return {
        providerId: provider.id,
        providerName: provider.name,
        baseUrl: provider.baseUrl,
        apiKeyId: apiKey.id,
        apiKeyName: apiKey.name || provider.name,
        apiKey: apiKey.apiKey,
        wireApi: resolveProviderWireApi(provider),
        authScheme: provider.authScheme,
        modelCatalog: resolveCodexModelProviderForApiKey(provider, apiKey.apiKey).modelCatalog ?? [],
      };
    },
    [getSelectedProviderApiKey],
  );

  const buildBatchTestPendingRecord = useCallback(
    (
      provider: CodexModelProvider,
      target: CodexModelProviderChatTestTarget,
      runStartedAt: number,
      explicitModel?: string | null,
    ): ProviderBatchTestRecordView => {
      const wireApi = target.wireApi ?? resolveProviderWireApi(provider);
      const modelId =
        explicitModel?.trim() ||
        selectProviderBatchTestModelId(wireApi, target.modelCatalog);
      return {
        providerId: target.providerId,
        providerName: target.providerName,
        apiKeyId: target.apiKeyId,
        apiKeyName: target.apiKeyName,
        wireApi,
        accessMode: "gateway",
        modelId,
        success: false,
        prompt: "",
        reply: null,
        error: null,
        durationMs: null,
        timestamp: runStartedAt,
        status: "pending",
      };
    },
    [],
  );

  const resolveBoundOAuthAccount = useCallback(
    (provider: CodexModelProvider): CodexAccount | null => {
      const boundId = (provider.boundOauthAccountId || "").trim();
      if (!boundId) return null;
      return oauthAccounts.find((item) => item.id === boundId) ?? null;
    },
    [oauthAccounts],
  );

  const maskAccountText = useCallback((value?: string | null): string => {
    const trimmed = (value || "").trim();
    if (!trimmed) return t("common.none", "暂无");
    if (trimmed.includes("@")) {
      const [name, domain] = trimmed.split("@");
      if (!domain) return trimmed;
      if (name.length <= 2) return `${name[0] || ""}***@${domain}`;
      return `${name.slice(0, 2)}***@${domain}`;
    }
    if (trimmed.length <= 6) return trimmed;
    return `${trimmed.slice(0, 3)}***${trimmed.slice(-2)}`;
  }, [t]);

  const resolvePresentation = useCallback(
    (account: CodexAccount) => buildCodexAccountPresentation(account, t),
    [t],
  );

  const resolvePlanKey = useCallback(
    (account: CodexAccount) => getCodexPlanFilterKey(account),
    [],
  );

  const normalizeTag = useCallback((tag: string) => tag.trim().toLowerCase(), []);

  const getInstanceName = useCallback(
    (instance: InstanceProfile | null): string => {
      if (!instance || instance.id === DEFAULT_INSTANCE_ID) {
        return t("codex.modelProviders.instance.default", "默认实例");
      }
      return instance.name;
    },
    [t],
  );

  /** 启动预览的目标实例下拉：与账号总览一致，默认实例排在最前。 */
  const launchPreviewInstanceOptions = useMemo(() => {
    const options = displayInstances
      .map((instance) => ({
        value: instance.id,
        label: getInstanceName(instance),
        isDefault: Boolean(instance.isDefault),
      }))
      .sort((left, right) => {
        if (left.isDefault !== right.isDefault) {
          return left.isDefault ? -1 : 1;
        }
        return left.label.localeCompare(right.label);
      })
      .map(({ value, label }) => ({ value, label }));
    if (!options.some((item) => item.value === DEFAULT_INSTANCE_ID)) {
      options.unshift({
        value: DEFAULT_INSTANCE_ID,
        label: t("codex.modelProviders.instance.default", "默认实例"),
      });
    }
    return options;
  }, [displayInstances, getInstanceName, t]);

  const isInstanceReady = useCallback(
    (instance: InstanceProfile | null): boolean =>
      !instance ||
      instance.id === DEFAULT_INSTANCE_ID ||
      instance.initialized !== false,
    [],
  );

  const currentEditingProvider = useMemo(
    () =>
      form.providerId
        ? (providers.find((item) => item.id === form.providerId) ?? null)
        : null,
    [form.providerId, providers],
  );
  const selectedPreset = useMemo(
    () => findCodexApiProviderPresetById(selectedPresetId),
    [selectedPresetId],
  );
  const selectedSponsorTemplate = useMemo(
    () =>
      sponsorProviderTemplates.find((template) => template.id === selectedSponsorTemplateId) ??
      null,
    [selectedSponsorTemplateId, sponsorProviderTemplates],
  );
  const openCreateModal = useCallback(() => {
    setAccountEditor(null);
    setEditorModelKeyId(null);
    setNotice(null);
    setFormError(null);
    setExistingApiKeySearchQuery("");
    setEditingApiKey(null);
    setForm({
      ...EMPTY_FORM,
      wireApi: resolveDefaultProviderWireApi(CODEX_API_PROVIDER_CUSTOM_ID),
      enableModePreference: resolveEnableModePreferenceForWireApi(
        resolveDefaultProviderWireApi(CODEX_API_PROVIDER_CUSTOM_ID),
      ),
    });
    setSelectedPresetId(CODEX_API_PROVIDER_CUSTOM_ID);
    setSelectedSponsorTemplateId(null);
    setShowModal(true);
  }, []);

  const toggleProviderSelected = useCallback((providerId: string) => {
    setSelectedProviderIds((previous) => {
      const next = new Set(previous);
      if (next.has(providerId)) {
        next.delete(providerId);
      } else {
        next.add(providerId);
      }
      return next;
    });
  }, []);

  const toggleSelectAllProviders = useCallback((providerIds: string[]) => {
    setSelectedProviderIds((previous) => {
      const next = new Set(previous);
      const allSelected =
        providerIds.length > 0 && providerIds.every((id) => next.has(id));
      providerIds.forEach((id) => {
        if (allSelected) {
          next.delete(id);
        } else {
          next.add(id);
        }
      });
      return next;
    });
  }, []);

  const openEditModal = useCallback((provider: CodexModelProvider, account?: CodexAccount, modelKeyId?: string) => {
    setNotice(null);
    setFormError(null);
    setExistingApiKeySearchQuery("");
    setEditingApiKey(null);
    const resolvedWireApi = resolveProviderWireApi(provider);
    const selectedKey = modelKeyId !== undefined
      ? provider.apiKeys.find(key => key.id === modelKeyId)
      : provider.apiKeys.find(key => key.apiKey.trim() === account?.openai_api_key?.trim());
    const modelConfig = selectedKey ? resolveCodexModelProviderForAccount(provider, selectedKey.apiKey, account) : account ? {
      ...provider, modelCatalog: account.api_model_catalog, modelContextWindows: account.api_model_context_windows,
      supportsVision: account.api_supports_vision === true,
      modelCapabilities: Object.fromEntries(Object.entries(account.api_model_vision_support ?? {}).map(([model, supportsVision]) => [model, { supportsVision }])),
      visionRoutingModel: account.api_vision_routing_model ?? undefined,
    } : provider;
    setAccountEditor(account ? { accountId: account.id, apiKeyId: selectedKey?.id ?? "__new__", syncModels: account.api_sync_model_catalog_to_codex === true } : null);
    setEditorModelKeyId(selectedKey?.id ?? (account ? "__new__" : null));
    setForm({
      providerId: provider.id,
      name: provider.name,
      baseUrl: provider.baseUrl,
      modelCatalogText: (modelConfig.modelCatalog ?? []).join("\n"),
      modelContextWindowsDraft: contextWindowDraftsFromRecord(
        modelConfig.modelContextWindows,
        modelConfig.modelCatalog ?? [],
      ),
      supportsVision: modelConfig.supportsVision === true,
      visionModelText: visionModelTextFromCapabilities(modelConfig.modelCapabilities),
      visionModelStates: visionModelStatesFromCapabilities(modelConfig.modelCapabilities),
      visionRoutingModel: modelConfig.visionRoutingModel ?? "",
      website: provider.website ?? "",
      apiKeyUrl: provider.apiKeyUrl ?? "",
      wireApi: resolvedWireApi,
      authScheme: provider.authScheme ?? "x-api-key",
      supportsWebsockets:
        resolvedWireApi === "responses" && provider.supportsWebsockets === true,
      enableModePreference:
        provider.enableModePreference ??
        resolveEnableModePreferenceForWireApi(
          resolvedWireApi,
          resolveCodexApiProviderPresetId(provider.baseUrl),
        ),
      integrationType: provider.integrationType ?? "",
      customUsageText: provider.customUsage ? JSON.stringify(provider.customUsage, null, 2) : "",
      newApiKeyName: account && !selectedKey ? account.account_name ?? "" : "",
      newApiKey: account && !selectedKey && modelKeyId === undefined ? account.openai_api_key ?? "" : "",
      newUsageApiKey: "",
    });
    setSelectedPresetId(resolveCodexApiProviderPresetId(provider.baseUrl));
    setSelectedSponsorTemplateId(null);
    setShowModal(true);
  }, []);

  useEffect(() => {
    if (!editingAccountId) { openedAccountEditorRef.current = null; return; }
    if (openedAccountEditorRef.current === editingAccountId) return;
    const account = accounts.find(item => item.id === editingAccountId);
    if (!account) return;
    openedAccountEditorRef.current = editingAccountId;
    const baseUrl = resolveAccountUsageBaseUrl(account);
    const endpoint = normalizeCodexModelProviderBaseUrl(baseUrl);
    const provider = endpoint && providers.find(item => normalizeCodexModelProviderBaseUrl(item.baseUrl) === endpoint);
    if (provider) { openEditModal(provider, account); return; }
    // An account without a saved provider opens immediately from its local snapshot.
    openEditModal({
      id: "", name: account.api_provider_name || account.account_name || baseUrl,
      baseUrl, wireApi: account.api_wire_api ?? "responses", authScheme: account.api_auth_scheme ?? "x-api-key",
      supportsWebsockets: account.api_supports_websockets === true, supportsVision: account.api_supports_vision === true,
      modelCatalog: account.api_model_catalog, modelContextWindows: account.api_model_context_windows,
      modelCapabilities: Object.fromEntries(Object.entries(account.api_model_vision_support ?? {}).map(([model, supportsVision]) => [model, { supportsVision }])),
      visionRoutingModel: account.api_vision_routing_model ?? undefined,
      apiKeys: [], createdAt: Date.now(), updatedAt: Date.now(),
    }, account);
    setForm(current => ({ ...current, providerId: null, newApiKey: account.openai_api_key ?? "", newApiKeyName: account.account_name ?? "" }));
  }, [editingAccountId, accounts, providers, openEditModal]);

  const selectEditorModelKey = useCallback((keyId: string) => {
    if (!currentEditingProvider) return;
    const key = currentEditingProvider.apiKeys.find(item => item.id === keyId);
    const account = accounts.find(item => item.id === accountEditor?.accountId);
    const config = key ? resolveCodexModelProviderForAccount(currentEditingProvider, key.apiKey, account) : currentEditingProvider;
    setEditorModelKeyId(key?.id ?? (keyId === "__new__" ? "__new__" : null));
    setFormError(null);
    setForm(current => ({ ...current, modelCatalogText: (config.modelCatalog ?? []).join("\n"),
      modelContextWindowsDraft: contextWindowDraftsFromRecord(config.modelContextWindows, config.modelCatalog ?? []),
      supportsVision: config.supportsVision === true, visionModelText: visionModelTextFromCapabilities(config.modelCapabilities),
      visionModelStates: visionModelStatesFromCapabilities(config.modelCapabilities), visionRoutingModel: config.visionRoutingModel ?? "" }));
  }, [accountEditor?.accountId, accounts, currentEditingProvider]);

  const selectAccountEditorProvider = useCallback((providerId: string) => {
    const provider = providers.find(item => item.id === providerId);
    const account = accounts.find(item => item.id === accountEditor?.accountId);
    if (provider && account) {
      openEditModal(provider, {
        ...account,
        api_sync_model_catalog_to_codex: accountEditor?.syncModels,
      }, provider.apiKeys[0]?.id ?? "__new__");
    }
  }, [providers, accounts, accountEditor, openEditModal]);

  const closeModal = useCallback(() => {
    if (saving) return;
    setEditingApiKey(null);
    setShowModal(false);
    setFormError(null);
    setAccountEditor(null);
    onAccountEditorClose?.();
  }, [saving, onAccountEditorClose]);

  useEscClose(showModal, closeModal);

  const mutateForm = useCallback((patch: Partial<ProviderFormState>) => {
    setFormError(null);
    setForm((prev) => ({ ...prev, ...patch }));
  }, []);

  useEffect(() => {
    const resolved = resolveCodexApiProviderPresetId(form.baseUrl);
    setSelectedPresetId((prev) => (prev === resolved ? prev : resolved));
  }, [form.baseUrl]);

  const handleSelectProviderPreset = useCallback(
    (presetId: string) => {
      setSelectedPresetId(presetId);
      setSelectedSponsorTemplateId(null);
      if (presetId === CODEX_API_PROVIDER_CUSTOM_ID) {
        mutateForm({ supportsWebsockets: false });
        return;
      }
      const preset = findCodexApiProviderPresetById(presetId);
      if (!preset) return;
      const wireApi = resolveDefaultProviderWireApi(preset.id);
      mutateForm({
        name: preset.name,
        baseUrl: preset.baseUrls[0] ?? "",
        modelCatalogText: (preset.modelCatalog ?? []).join("\n"),
        modelContextWindowsDraft: contextWindowDraftsFromRecord(
          undefined,
          preset.modelCatalog ?? [],
        ),
        supportsVision: false,
        visionModelText: (preset.visionModelCatalog ?? []).join("\n"),
        visionModelStates: Object.fromEntries(
          (preset.visionModelCatalog ?? []).map((model) => [
            model.trim().toLowerCase(),
            true,
          ]),
        ),
        visionRoutingModel: "",
        website: preset.website ?? "",
        apiKeyUrl: preset.apiKeyUrl ?? "",
        wireApi,
        supportsWebsockets: false,
        enableModePreference: resolveEnableModePreferenceForWireApi(
          wireApi,
          preset.id,
        ),
        integrationType: "",
      });
    },
    [mutateForm],
  );

  const handleSelectSponsorTemplate = useCallback(
    (template: SponsorProviderTemplate) => {
      setSelectedSponsorTemplateId(template.id);
      setSelectedPresetId(CODEX_API_PROVIDER_CUSTOM_ID);
      const wireApi = resolveDefaultProviderWireApi(
        null,
        template.wireApi ?? null,
      );
      mutateForm({
        name: template.name,
        baseUrl: template.baseUrl,
        modelCatalogText: template.modelCatalog.join("\n"),
        modelContextWindowsDraft: contextWindowDraftsFromRecord(
          undefined,
          template.modelCatalog,
        ),
        supportsVision: template.supportsVision,
        visionModelText: "",
        visionRoutingModel: "",
        website: template.website,
        apiKeyUrl: template.apiKeyUrl,
        wireApi,
        supportsWebsockets: false,
        enableModePreference: resolveEnableModePreferenceForWireApi(wireApi),
        integrationType: template.integrationType ?? "",
      });
    },
    [mutateForm],
  );

  const handleSelectPresetEndpoint = useCallback(
    (baseUrl: string) => {
      setSelectedSponsorTemplateId(null);
      mutateForm({ baseUrl });
    },
    [mutateForm],
  );

  const parseServiceError = useCallback(
    (err: unknown): string => {
      const raw = String(err ?? "");
      if (raw.includes("PROVIDER_NAME_REQUIRED")) {
        return t(
          "codex.modelProviders.validation.nameRequired",
          "供应商名称不能为空",
        );
      }
      if (raw.includes("PROVIDER_BASE_URL_INVALID")) {
        return t(
          "codex.modelProviders.validation.baseUrlInvalid",
          "Base URL 格式无效",
        );
      }
      if (raw.includes("PROVIDER_BASE_URL_EXISTS")) {
        return t(
          "codex.modelProviders.validation.baseUrlExists",
          "该 Base URL 已存在",
        );
      }
      if (raw.includes("PROVIDER_NOT_FOUND")) {
        return t(
          "codex.modelProviders.validation.providerNotFound",
          "供应商不存在",
        );
      }
      return raw.replace(/^Error:\s*/, "");
    },
    [t],
  );

  const providerBatchTestCounts = useMemo(() => {
    const records = batchTestSession?.records ?? [];
    return {
      all: records.length,
      pending: records.filter((record) => record.status === "pending").length,
      running: records.filter((record) => record.status === "running").length,
      success: records.filter((record) => record.status === "success").length,
      error: records.filter((record) => record.status === "error").length,
      cancelled: records.filter((record) => record.status === "cancelled").length,
    };
  }, [batchTestSession?.records]);

  const providerBatchTestFilterOptions = useMemo(
    () => [
      {
        key: "all" as const,
        label: t("codex.modelProviders.batchTest.status.all", "全部"),
        count: providerBatchTestCounts.all,
        tone: "all",
      },
      {
        key: "success" as const,
        label: t("codex.modelProviders.batchTest.status.success", "成功"),
        count: providerBatchTestCounts.success,
        tone: "success",
      },
      {
        key: "error" as const,
        label: t("codex.modelProviders.batchTest.status.error", "失败"),
        count: providerBatchTestCounts.error,
        tone: "error",
      },
      {
        key: "running" as const,
        label: t("codex.modelProviders.batchTest.status.running", "测试中"),
        count: providerBatchTestCounts.running,
        tone: "running",
      },
      {
        key: "pending" as const,
        label: t("codex.modelProviders.batchTest.status.pending", "等待中"),
        count: providerBatchTestCounts.pending,
        tone: "pending",
      },
      {
        key: "cancelled" as const,
        label: t("common.cancelled", "已取消"),
        count: providerBatchTestCounts.cancelled,
        tone: "cancelled",
      },
    ],
    [providerBatchTestCounts, t],
  );

  const filteredProviderBatchTestRecords = useMemo(() => {
    const records = batchTestSession?.records ?? [];
    if (batchTestFilter === "all") return records;
    return records.filter((record) => record.status === batchTestFilter);
  }, [batchTestFilter, batchTestSession?.records]);

  const toggleBatchTestResultProvider = useCallback((providerId: string) => {
    setBatchTestResultSelectedProviderIds((previous) => {
      const next = new Set(previous);
      if (next.has(providerId)) {
        next.delete(providerId);
      } else {
        next.add(providerId);
      }
      return next;
    });
  }, []);

  const toggleAllVisibleBatchTestResults = useCallback(() => {
    setBatchTestResultSelectedProviderIds((previous) => {
      const visibleIds = filteredProviderBatchTestRecords.map((record) => record.providerId);
      const next = new Set(previous);
      const allSelected =
        visibleIds.length > 0 && visibleIds.every((id) => next.has(id));
      visibleIds.forEach((id) => {
        if (allSelected) {
          next.delete(id);
        } else {
          next.add(id);
        }
      });
      return next;
    });
  }, [filteredProviderBatchTestRecords]);

  const selectFailedBatchTestResults = useCallback(() => {
    setBatchTestResultSelectedProviderIds(
      new Set(
        (batchTestSession?.records ?? [])
          .filter((record) => record.status === "error")
          .map((record) => record.providerId),
      ),
    );
  }, [batchTestSession?.records]);

  const formatProviderBatchTestErrorMessage = useCallback(
    (error?: string | null) => {
      const text = (error ?? "").trim();
      if (!text) {
        return t(
          "codex.modelProviders.batchTest.unknownError",
          "未知错误",
        );
      }
      if (
        text
          .toLowerCase()
          .includes("this account only allows codex official clients")
      ) {
        return t(
          "codex.modelProviders.batchTest.officialClientOnlyError",
          "该供应商限制只允许 Codex 官方客户端请求；当前一键测试已走本地网关，但上游仍拒绝了这次测试请求。请以官方 Codex 实际启动后的表现为准。",
        );
      }
      return text;
    },
    [t],
  );

  const handleStartBatchProviderTest = useCallback(async () => {
    if (batchTestSession?.running) return;
    const selectedProviders = providers.filter((provider) =>
      batchTestSelectedProviderIds.has(provider.id),
    );
    const targets: CodexModelProviderChatTestTarget[] = [];
    const pendingRecords: ProviderBatchTestRecordView[] = [];
    const startedAt = Date.now();
    for (const provider of selectedProviders) {
      const target = buildBatchTestTarget(provider);
      if (!target) continue;
      targets.push(target);
      pendingRecords.push(
        buildBatchTestPendingRecord(
          provider,
          target,
          startedAt,
          resolvedBatchTestModel,
        ),
      );
    }
    if (targets.length === 0) {
      setBatchTestError(
        t(
          "codex.modelProviders.batchTest.emptySelection",
          "请选择至少一个带 API Key 的供应商。",
        ),
      );
      return;
    }
    const runId = createProviderBatchTestRunId();
    latestBatchTestRunIdRef.current = runId;
    cancelledBatchTestRunIdsRef.current.delete(runId);
    setBatchTestCancelling(false);
    setNotice(null);
    setBatchTestError(null);
    setBatchTestResultSelectedProviderIds(new Set());
    setBatchTestFilter("all");
    setBatchTestStep("results");
    setBatchTestSession({
      runId,
      total: targets.length,
      completed: 0,
      successCount: 0,
      failureCount: 0,
      running: true,
      cancelled: false,
      startedAt,
      records: pendingRecords,
    });
    try {
      const result = await testCodexModelProviderChatBatch({
        targets,
        runId,
        model: resolvedBatchTestModel,
      });
      if (cancelledBatchTestRunIdsRef.current.has(result.runId)) {
        cancelledBatchTestRunIdsRef.current.delete(result.runId);
        return;
      }
      if (latestBatchTestRunIdRef.current !== result.runId) return;
      const records = [...result.records].sort(compareCodexModelProviderChatTestRecords);
      if (records.length > 1) {
        setProviderTestOrder(new Map(records.map((record, index) => [record.providerId, index])));
      }
      setBatchTestSession((current) => {
        if (!current || current.runId !== result.runId) return current;
        return {
          ...current,
          total: result.records.length,
          completed: result.records.length,
          successCount: result.successCount,
          failureCount: result.failureCount,
          running: false,
          cancelled: false,
          records: records.map(toProviderBatchTestRecordView),
        };
      });
    } catch (err) {
      if (cancelledBatchTestRunIdsRef.current.has(runId)) {
        cancelledBatchTestRunIdsRef.current.delete(runId);
        return;
      }
      if (latestBatchTestRunIdRef.current !== runId) return;
      const errorText = parseServiceError(err);
      setBatchTestError(errorText);
      setBatchTestSession((current) =>
        current
          ? {
              ...current,
              running: false,
              cancelled: false,
              errorText,
              records: current.records.map((record) =>
                record.status === "running"
                  ? { ...record, status: "error", error: errorText }
                  : record,
              ),
            }
          : current,
      );
    }
  }, [
    batchTestSelectedProviderIds,
    batchTestSession?.running,
    buildBatchTestPendingRecord,
    buildBatchTestTarget,
    parseServiceError,
    providers,
    resolvedBatchTestModel,
    t,
  ]);

  const handleDeleteBatchTestResults = useCallback(async () => {
    if (batchTestDeleting || providerDeletionRef.current || batchTestSession?.running) return;
    const providerIds = Array.from(batchTestResultSelectedProviderIds);
    if (providerIds.length === 0) return;
    const providerIdSet = new Set(providerIds);
    const targets = providers.filter(provider => providerIdSet.has(provider.id));
    const linkedAccountIds = findCodexModelProviderAccountIds(targets, accounts);
    const confirmed = await confirmDialog(
      t("codex.modelProviders.batchTest.deleteConfirm", {
        defaultValue:
          "确认删除选中的 {{providerCount}} 个供应商及其关联的 {{accountCount}} 个账号吗？",
        providerCount: providerIds.length,
        accountCount: linkedAccountIds.length,
      }),
      {
        title: t("common.delete", "删除"),
        kind: "warning",
        okLabel: t("common.delete", "删除"),
        cancelLabel: t("common.cancel", "取消"),
      },
    );
    if (!confirmed) return;

    setBatchTestDeleting(true);
    setBatchTestError(null);
    try {
      if (!await deleteProvidersAndAccounts(targets, linkedAccountIds)) return;
      setSelectedProviderIds((previous) => {
        const next = new Set(previous);
        providerIds.forEach((providerId) => next.delete(providerId));
        return next;
      });
      setBatchTestSelectedProviderIds((previous) => {
        const next = new Set(previous);
        providerIds.forEach((providerId) => next.delete(providerId));
        return next;
      });
      setBatchTestResultSelectedProviderIds(new Set());
      setBatchTestSession((current) => {
        if (!current) return current;
        const nextRecords = current.records.filter(
          (record) => !providerIdSet.has(record.providerId),
        );
        return {
          ...current,
          total: nextRecords.length,
          completed: nextRecords.filter(
            (record) => record.status === "success" || record.status === "error",
          ).length,
          successCount: nextRecords.filter((record) => record.status === "success").length,
          failureCount: nextRecords.filter((record) => record.status === "error").length,
          records: nextRecords,
        };
      });
      setNotice({
        tone: "success",
        text: t("codex.modelProviders.batchTest.deleteSuccess", {
          defaultValue:
            "已删除 {{providerCount}} 个供应商和 {{accountCount}} 个关联账号。",
          providerCount: providerIds.length,
          accountCount: linkedAccountIds.length,
        }),
      });
    } catch (err) {
      setBatchTestError(
        t("codex.modelProviders.batchTest.deleteFailed", {
          defaultValue: "删除选中项失败：{{error}}",
          error: parseServiceError(err),
        }),
      );
    } finally {
      setBatchTestDeleting(false);
    }
  }, [
    accounts,
    providers,
    deleteProvidersAndAccounts,
    batchTestDeleting,
    batchTestResultSelectedProviderIds,
    batchTestSession?.running,
    parseServiceError,
    t,
  ]);

  const handleSaveProvider = useCallback(async () => {
    if (saving) return;
    setFormError(null);
    setNotice(null);

    const name = form.name.trim();
    const baseUrl = form.baseUrl.trim();
    const normalizedBaseUrl = normalizeCodexModelProviderBaseUrl(baseUrl);
    const modelCatalog = parseModelCatalogText(form.modelCatalogText);
    let customUsage: CustomProviderUsage | undefined;
    try {
      if (!accountEditor && !isOpenAIOfficialUsageUrl(baseUrl)) {
        customUsage = parseCustomProviderUsage(form.customUsageText, baseUrl);
      }
    } catch {
      setFormError(t("codex.customProviderUsage.invalid", "请检查额度查询 JSON、接口地址是否与供应商同源，以及字段映射。"));
      return;
    }
    const parsedWindows = parseContextWindowDrafts(
      form.modelContextWindowsDraft,
      modelCatalog,
    );
    if (!parsedWindows.ok) {
      setFormError(
        t(
          "codex.experimentalModelCatalog.models.validation.contextWindow",
          "上下文窗口必须是大于 0 的整数",
        ),
      );
      return;
    }
    const modelCapabilities = buildProviderModelVisionCapabilities(
      form.visionModelText,
      form.visionModelStates,
      modelCatalog,
      form.supportsVision,
    );
    const visionRoutingModel = form.visionRoutingModel.trim();
    const providerToUpdate = currentEditingProvider ?? (accountEditor && normalizedBaseUrl
      ? providers.find(provider => normalizeCodexModelProviderBaseUrl(provider.baseUrl) === normalizedBaseUrl)
      : undefined);
    const isCreate = !providerToUpdate;
    const existingKeyCount = providerToUpdate?.apiKeys.length ?? 0;
    const selectedAccountKey = providerToUpdate?.apiKeys.find(key => key.id === accountEditor?.apiKeyId);
    const needsNewKey = isCreate || existingKeyCount === 0 || editorModelKeyId === "__new__" || (accountEditor && !selectedAccountKey);
    const newApiKey = form.newApiKey.trim() || (needsNewKey ? resolveOllamaLocalPlaceholderKey(baseUrl) : "");

    if (!name) {
      setFormError(
        t("codex.modelProviders.validation.nameRequired", "供应商名称不能为空"),
      );
      return;
    }
    if (!normalizedBaseUrl) {
      setFormError(
        t(
          "codex.modelProviders.validation.baseUrlInvalid",
          "Base URL 格式无效",
        ),
      );
      return;
    }
    if (!isValidProviderApiKeyUrl(form.apiKeyUrl)) {
      setFormError(t("codex.modelProviders.validation.apiKeyUrlInvalid"));
      return;
    }
    if ((isCreate || editorModelKeyId === "__new__") && !newApiKey) {
      setFormError(
        t(
          "codex.modelProviders.validation.apiKeyRequiredOnCreate",
          "新增供应商时必须至少填写一个 API Key",
        ),
      );
      return;
    }
    if (!isCreate && existingKeyCount === 0 && !newApiKey) {
      setFormError(
        t(
          "codex.modelProviders.validation.apiKeyRequiredWhenEmpty",
          "当前供应商没有可用 API Key，请先添加一个",
        ),
      );
      return;
    }

    if (accountEditor && !selectedAccountKey && !newApiKey) {
      setFormError(t("codex.quickSwitch.validation.apiKeyRequired"));
      return;
    }
    const modelConfig = { modelCatalog, modelContextWindows: parsedWindows.windows,
      supportsVision: form.supportsVision, modelCapabilities, visionRoutingModel: visionRoutingModel || null };
    const boundCatalog = selectedAccountKey && selectedAccountKey.id !== editorModelKeyId
      ? selectedAccountKey.modelCatalog ?? (editorModelKeyId ? providerToUpdate?.modelCatalog : modelCatalog)
      : accountEditor?.apiKeyId === "__new__" && editorModelKeyId && editorModelKeyId !== "__new__"
        ? providerToUpdate?.modelCatalog : modelCatalog;
    const effectiveWireApi = resolveCodexProviderCapabilityProfile({ baseUrl, wireApi: form.wireApi }).wireApi;
    if (accountEditor?.syncModels && effectiveWireApi === "responses" && resolveCodexApiProviderPresetId(baseUrl) !== "openai_official" && !boundCatalog?.length) {
      setFormError(t("codex.api.modelCatalog.syncRequiresModels"));
      return;
    }
    setSaving(true);
    try {
      let savedProvider: CodexModelProvider | null = null;
      if (!providerToUpdate) {
        savedProvider = await createCodexModelProvider({
          name,
          baseUrl,
          sourceTag: selectedSponsorTemplate?.id,
          modelCatalog,
          modelContextWindows: parsedWindows.windows,
          supportsVision: form.supportsVision,
          modelCapabilities,
          visionRoutingModel,
          website: form.website,
          apiKeyUrl: form.apiKeyUrl,
          wireApi: effectiveWireApi,
          authScheme: form.authScheme,
          supportsWebsockets: form.supportsWebsockets,
          enableModePreference: form.enableModePreference,
          integrationType: form.integrationType || undefined,
          customUsage,
          initialApiKey: newApiKey || undefined,
          initialApiKeyName: form.newApiKeyName,
          initialUsageApiKey: form.newUsageApiKey,
        });
      } else {
        savedProvider = await updateCodexModelProvider(providerToUpdate.id, {
          name,
          baseUrl,
          sourceTag: selectedSponsorTemplate?.id ?? providerToUpdate.sourceTag ?? null,
          ...(editorModelKeyId === "__new__" ? {} : editorModelKeyId ? { keyModelConfig: { apiKeyId: editorModelKeyId, config: modelConfig } } : modelConfig),
          website: form.website,
          apiKeyUrl: form.apiKeyUrl,
          wireApi: effectiveWireApi,
          authScheme: form.authScheme,
          supportsWebsockets: form.supportsWebsockets,
          enableModePreference: form.enableModePreference,
          integrationType: form.integrationType || null,
          ...(accountEditor ? {} : { customUsage: customUsage ?? null }),
        });
        if (newApiKey) {
          savedProvider = await addApiKeyToCodexModelProvider(
            providerToUpdate.id,
            newApiKey,
            form.newApiKeyName,
            form.newUsageApiKey,
          );
          if (editorModelKeyId === "__new__") {
            const key = savedProvider.apiKeys.find(item => item.apiKey.trim() === newApiKey)!;
            savedProvider = await updateCodexModelProvider(savedProvider.id, { keyModelConfig: { apiKeyId: key.id, config: modelConfig } });
            setEditorModelKeyId(key.id);
          }
        }
      }
      // Keep the persisted provider available after a downstream sync failure so retry is idempotent.
      setProviders(current => [...current.filter(item => item.id !== savedProvider!.id), savedProvider!]);
      setForm(current => ({ ...current, providerId: savedProvider!.id, newApiKey: "", newApiKeyName: "", newUsageApiKey: "" }));
      if (accountEditor) {
        const key = savedProvider.apiKeys.find(item => item.id === accountEditor.apiKeyId)
          ?? savedProvider.apiKeys.find(item => newApiKey && item.apiKey.trim() === newApiKey);
        if (!key) throw new Error(t("codex.quickSwitch.validation.apiKeyRequired"));
        setAccountEditor(current => current ? { ...current, apiKeyId: key.id } : null);
        const snapshot = buildCodexModelProviderAccountSnapshot(savedProvider, key.name, key.apiKey);
        await updateCodexApiKeyCredentials(accountEditor.accountId, key.apiKey, snapshot.apiBaseUrl,
          snapshot.apiProviderMode, snapshot.apiProviderId, snapshot.apiProviderName, snapshot.apiModelCatalog,
          snapshot.apiSupportsVision, snapshot.apiModelVisionSupport, snapshot.apiVisionRoutingModel,
          snapshot.apiWireApi, snapshot.apiSupportsWebsockets,
          accountEditor.syncModels && snapshot.apiWireApi === "responses" && snapshot.apiProviderMode !== "openai_builtin",
          snapshot.accountName, snapshot.apiModelContextWindows, savedProvider.authScheme ?? "x-api-key");
      }
      if (savedProvider && providerToUpdate) {
        const linkedAccountIds = findCodexAccountsReferencingModelProvider(providerToUpdate, accounts);
        const previousBaseUrl = normalizeCodexModelProviderBaseUrl(providerToUpdate.baseUrl);
        if (linkedAccountIds.length > 0) {
          const presetId = resolveCodexApiProviderPresetId(savedProvider.baseUrl);
          const isOpenAIOfficial = presetId === "openai_official";
          const wireApi = resolveProviderWireApi(savedProvider);
          let updatedAccountCount = 0;
          for (const accountId of linkedAccountIds) {
            if (accountId === accountEditor?.accountId) continue;
            const account = accounts.find((item) => item.id === accountId);
            if (!account) continue;
            if (account.api_provider_id?.trim() !== providerToUpdate.id.trim()) {
              const accountBaseUrl = account.api_base_url?.trim() || resolveAccountUsageBaseUrl(account);
              if (normalizeCodexModelProviderBaseUrl(accountBaseUrl) !== previousBaseUrl) continue;
            }
            const key = savedProvider.apiKeys.find((item) => item.apiKey.trim() === account.openai_api_key?.trim());
            updatedAccountCount += await syncCodexApiKeyProviderAccounts({
              accountIds: [accountId],
              ...buildCodexModelProviderAccountSnapshot(savedProvider, key?.name, account.openai_api_key),
              apiProviderMode: isOpenAIOfficial ? "openai_builtin" : "custom",
              apiWireApi: wireApi,
            });
          }
          if (updatedAccountCount > 0) {
            await emitAccountsChanged({
              platformId: "codex",
              reason: "provider-snapshot-sync",
            });
          }
        }
      }
      await emitAccountsChanged({ platformId: "codex", reason: "provider-snapshot-sync" });
      await fetchAccounts();
      await reloadProviders(false);
      setAccountEditor(null);
      onAccountEditorClose?.();
      setShowModal(false);
      setForm(EMPTY_FORM);
      setFormError(null);
      setNotice({
        tone: "success",
        text: currentEditingProvider
          ? `${t("codex.modelProviders.saveSuccess", "模型供应商已保存")} ${t(
              "codex.modelProviders.settingsRestartHint",
              "供应商配置已更新。若关联的 Codex 或 API 服务正在运行，请重启后生效。",
            )}`
          : t("codex.modelProviders.saveSuccess", "模型供应商已保存"),
      });
    } catch (err) {
      setFormError(parseServiceError(err));
    } finally {
      setSaving(false);
    }
  }, [
    accountEditor,
    editorModelKeyId,
    onAccountEditorClose,
    fetchAccounts,
    accounts,
    providers,
    currentEditingProvider,
    currentEditingProvider?.apiKeys.length,
    form,
    parseServiceError,
    reloadProviders,
    saving,
    selectedSponsorTemplate?.id,
    t,
  ]);

  const handleDeleteProvider = useCallback(
    async (provider: CodexModelProvider) => {
      if (providerDeletionRef.current) return;
      const linkedAccountIds = findCodexModelProviderAccountIds([provider], accounts);
      const confirmed = await confirmDialog(
        t(linkedAccountIds.length > 0
          ? "codex.modelProviders.confirmDeleteWithAccounts"
          : "codex.modelProviders.confirmDelete", {
          name: provider.name,
          count: linkedAccountIds.length,
        }),
        {
          title: t("common.confirm", "确认"),
          kind: "warning",
          okLabel: t("common.delete", "删除"),
          cancelLabel: t("common.cancel", "取消"),
        },
      );
      if (!confirmed) return;
      setNotice(null);
      try {
        if (!await deleteProvidersAndAccounts([provider], linkedAccountIds)) return;
        setSelectedProviderIds(previous => {
          const next = new Set(previous);
          next.delete(provider.id);
          return next;
        });
      } catch (err) {
        setNotice({
          tone: "error",
          text: t("codex.modelProviders.deleteFailed", {
            defaultValue: "删除供应商失败：{{error}}",
            error: parseServiceError(err),
          }),
        });
      }
    },
    [accounts, deleteProvidersAndAccounts, parseServiceError, t],
  );

  const handleDeleteApiKey = useCallback(
    async (provider: CodexModelProvider, apiKey: CodexModelProviderApiKey) => {
      if (saving) return;
      setFormError(null);
      setNotice(null);
      setSaving(true);
      try {
        await removeApiKeyFromCodexModelProvider(provider.id, apiKey.id);
        await reloadProviders(false);
      } catch (err) {
        setFormError(t("codex.modelProviders.deleteApiKeyFailed", {
          defaultValue: "删除 API Key 失败：{{error}}",
          error: parseServiceError(err),
        }));
      } finally {
        setSaving(false);
      }
    },
    [parseServiceError, reloadProviders, saving, t],
  );

  const handleSaveApiKeyEdit = useCallback(async () => {
    if (!editingApiKey || saving) return;
    const provider = providers.find((item) => item.id === editingApiKey.providerId);
    if (!provider) return;

    setFormError(null);
    const nextApiKey = editingApiKey.apiKey.trim();
    if (!nextApiKey) {
      setFormError(t("codex.modelProviders.validation.apiKeyRequired"));
      return;
    }

    setSaving(true);
    try {
      const savedProvider = await updateApiKeyOnCodexModelProvider(
        provider.id,
        editingApiKey.apiKeyId,
        nextApiKey,
        editingApiKey.name,
      );
      const previousApiKey = editingApiKey.originalApiKey.trim();
      const normalizedProviderBaseUrl = normalizeCodexModelProviderBaseUrl(
        savedProvider.baseUrl,
      );
      const linkedAccounts = accounts.filter(
        (account) =>
          isCodexApiKeyAccount(account) &&
          account.openai_api_key?.trim() === previousApiKey &&
          normalizeCodexModelProviderBaseUrl(resolveAccountUsageBaseUrl(account)) ===
            normalizedProviderBaseUrl,
      );
      const presetId = resolveCodexApiProviderPresetId(savedProvider.baseUrl);
      const isOpenAIOfficial = presetId === "openai_official";
      const wireApi = resolveProviderWireApi(savedProvider);
      const inferredApiProviderMode = isOpenAIOfficial ? "openai_builtin" : "custom";
      const apiProviderId =
        presetId === CODEX_API_PROVIDER_CUSTOM_ID ? savedProvider.id : presetId;
      for (const account of linkedAccounts) {
        const apiProviderMode = account.api_provider_mode ?? inferredApiProviderMode;
        await updateCodexApiKeyCredentials(
          account.id,
          nextApiKey,
          savedProvider.baseUrl,
          apiProviderMode,
          apiProviderId,
          savedProvider.name,
          account.api_model_catalog,
          account.api_supports_vision === true,
          account.api_model_vision_support ?? {},
          account.api_vision_routing_model ?? undefined,
          account.api_wire_api ?? wireApi,
          account.api_supports_websockets === true,
          account.api_sync_model_catalog_to_codex,
          account.account_name,
          account.api_model_context_windows,
          savedProvider.authScheme,
        );
      }
      await reloadProviders(false);
      if (linkedAccounts.length > 0) {
        await emitAccountsChanged({
          platformId: "codex",
          reason: "provider-api-key-updated",
        });
      }
      setEditingApiKey(null);
      setNotice({
        tone: "success",
        text: t("codex.localAccess.apiKeyUpdateSuccess"),
      });
    } catch (err) {
      const raw = String(err ?? "");
      const message = raw.includes("API_KEY_EXISTS")
        ? t("codex.modelProviders.validation.apiKeyExists")
        : raw.includes("API_KEY_REQUIRED")
          ? t("codex.modelProviders.validation.apiKeyRequired")
          : t("codex.modelProviders.updateApiKeyFailed", {
              defaultValue: "更新 API Key 失败：{{error}}",
              error: raw.replace(/^Error:\s*/, ""),
            });
      setFormError(message);
    } finally {
      setSaving(false);
    }
  }, [accounts, editingApiKey, providers, reloadProviders, saving, t]);

  const handleRenameApiKey = useCallback(
    async (provider: CodexModelProvider, apiKey: CodexModelProviderApiKey) => {
      const next = window.prompt(
        t("codex.modelProviders.renameApiKeyPrompt", "重命名 API Key"),
        apiKey.name || "",
      );
      if (next === null) return;
      try {
        const previousName = apiKey.name;
        await renameApiKeyOnCodexModelProvider(provider.id, apiKey.id, next);
        const normalizedProviderBaseUrl = normalizeCodexModelProviderBaseUrl(
          provider.baseUrl,
        );
        const nextName = resolveCodexModelProviderAccountName(provider.name, next);
        const accountsToRename = accounts.filter(
          (account) =>
            isCodexApiKeyAccount(account) &&
            account.openai_api_key?.trim() === apiKey.apiKey.trim() &&
            (account.api_provider_id === provider.id ||
              normalizeCodexModelProviderBaseUrl(resolveAccountUsageBaseUrl(account)) ===
                normalizedProviderBaseUrl) &&
            shouldSyncCodexModelProviderAccountName(
              account.account_name,
              provider.name,
              previousName,
            ),
        );
        if (accountsToRename.length > 0) {
          await Promise.all(
            accountsToRename.map((account) =>
              updateCodexAccountName(account.id, nextName),
            ),
          );
          await emitAccountsChanged({
            platformId: "codex",
            reason: "provider-api-key-rename",
          });
        }
        await reloadProviders();
        setNotice({
          tone: "success",
          text: t("codex.modelProviders.renameApiKeySuccess", "API Key 已重命名"),
        });
      } catch (err) {
        setNotice({
          tone: "error",
          text: t("codex.modelProviders.renameApiKeyFailed", {
            defaultValue: "重命名 API Key 失败：{{error}}",
            error: parseServiceError(err),
          }),
        });
      }
    },
    [accounts, parseServiceError, reloadProviders, t],
  );

  const handleBatchDeleteProviders = useCallback(async () => {
    if (providerDeletionRef.current) return;
    const ids = Array.from(selectedProviderIds);
    if (ids.length === 0) return;
    const targets = providers.filter(provider => selectedProviderIds.has(provider.id));
    const linkedAccountIds = findCodexModelProviderAccountIds(targets, accounts);
    const confirmed = await confirmDialog(
      t("codex.modelProviders.batchTest.deleteConfirm", {
        providerCount: targets.length,
        accountCount: linkedAccountIds.length,
      }),
      {
        title: t("common.delete", "删除"),
        kind: "warning",
      },
    );
    if (!confirmed) return;
    setNotice(null);
    try {
      if (!await deleteProvidersAndAccounts(targets, linkedAccountIds)) return;
      setSelectedProviderIds(new Set());
      setNotice({
        tone: "success",
        text: t("codex.modelProviders.batchTest.deleteSuccess", {
          providerCount: targets.length,
          accountCount: linkedAccountIds.length,
        }),
      });
    } catch (err) {
      setNotice({
        tone: "error",
        text: t("codex.modelProviders.deleteFailed", {
          defaultValue: "删除供应商失败：{{error}}",
          error: parseServiceError(err),
        }),
      });
    }
  }, [accounts, providers, deleteProvidersAndAccounts, parseServiceError, selectedProviderIds, t]);

  const handleProviderInstanceChange = useCallback(
    async (provider: CodexModelProvider, instanceId: string) => {
      setNotice(null);
      setLastEnabledProviderId(null);
      setProviders((previous) =>
        previous.map((item) =>
          item.id === provider.id
            ? { ...item, boundInstanceId: instanceId }
            : item,
        ),
      );
      try {
        const updated = await updateCodexModelProvider(provider.id, {
          boundInstanceId: instanceId,
        });
        setProviders((previous) =>
          previous.map((item) => (item.id === updated.id ? updated : item)),
        );
        await reloadProviders();
      } catch (err) {
        await reloadProviders();
        setNotice({
          tone: "error",
          text: t("codex.modelProviders.instance.saveFailed", {
            defaultValue: "保存实例绑定失败：{{error}}",
            error: parseServiceError(err),
          }),
        });
      }
    },
    [parseServiceError, reloadProviders, t],
  );

  const isOAuthBindingEligibleAccount = useCallback(
    (account: CodexAccount): boolean =>
      Boolean((account.tokens?.refresh_token || "").trim()),
    [],
  );

  const providerOauthTarget = useMemo(
    () =>
      providerOauthPickerId
        ? (providers.find((item) => item.id === providerOauthPickerId) ?? null)
        : null,
    [providerOauthPickerId, providers],
  );

  const providerOauthAccounts = useMemo(
    () => oauthAccounts.filter((account) => !isCodexApiKeyAccount(account)),
    [oauthAccounts],
  );

  const providerOauthEligibleAccounts = useMemo(
    () => providerOauthAccounts.filter(isOAuthBindingEligibleAccount),
    [isOAuthBindingEligibleAccount, providerOauthAccounts],
  );

  const selectedProviderOauthAccount = useMemo(
    () =>
      providerOauthEligibleAccounts.find(
        (item) => item.id === providerOauthSelectedAccountId,
      ) ?? null,
    [providerOauthEligibleAccounts, providerOauthSelectedAccountId],
  );

  const providerOauthHasExistingBinding = useMemo(
    () => Boolean(providerOauthTarget?.boundOauthAccountId?.trim()),
    [providerOauthTarget?.boundOauthAccountId],
  );

  const providerOauthTierCounts = useMemo(() => {
    const counts = createCodexPlanFilterCounts(
      providerOauthEligibleAccounts.length,
    );
    providerOauthEligibleAccounts.forEach((account) => {
      incrementCodexPlanFilterCount(counts, resolvePlanKey(account));
    });
    return counts;
  }, [providerOauthEligibleAccounts, resolvePlanKey]);

  const providerOauthTierFilterOptions = useMemo<MultiSelectFilterOption[]>(
    () =>
      buildCodexPlanFilterOptions(providerOauthTierCounts, {
        includeError: false,
        pendingLabel: t("codex.pendingAuth.badge", "待授权"),
        chatgptPlanLabel: t("chatgptPlan.title"),
      }),
    [providerOauthTierCounts, t],
  );

  const providerOauthAvailableTags = useMemo(() => {
    const tagSet = new Set<string>();
    providerOauthEligibleAccounts.forEach((account) => {
      (account.tags || []).forEach((tag) => {
        const trimmed = tag.trim();
        if (trimmed) tagSet.add(trimmed);
      });
    });
    return Array.from(tagSet).sort((a, b) => a.localeCompare(b));
  }, [providerOauthEligibleAccounts]);

  const toggleProviderOAuthFilterTypeValue = useCallback((value: string) => {
    setProviderOauthFilterTypes((prev) =>
      prev.includes(value)
        ? prev.filter((item) => item !== value)
        : [...prev, value],
    );
  }, []);

  const toggleProviderOAuthTagFilterValue = useCallback((tag: string) => {
    setProviderOauthTagFilter((prev) =>
      prev.includes(tag) ? prev.filter((item) => item !== tag) : [...prev, tag],
    );
  }, []);

  const providerOauthFilteredAccounts = useMemo(() => {
    let result = [...providerOauthEligibleAccounts];
    const query = providerOauthSearchQuery.trim().toLowerCase();
    if (query) {
      result = result.filter((account) => {
        const presentation = resolvePresentation(account);
        const searchable = [
          presentation.displayName,
          account.email,
          account.account_name,
          account.account_id,
          account.organization_id,
          account.plan_type,
          ...(account.tags || []),
        ]
          .filter(Boolean)
          .join(" ")
          .toLowerCase();
        return searchable.includes(query);
      });
    }
    if (providerOauthFilterTypes.length > 0) {
      const { selectedTypes } =
        splitValidityFilterValues(providerOauthFilterTypes);
      if (selectedTypes.size > 0) {
        result = result.filter((account) => {
          if (
            selectedTypes.has("ERROR") &&
            getCodexAccountQuotaError(account.quota_error)
          ) return true;
          return selectedTypes.has(resolvePlanKey(account));
        });
      }
    }
    if (providerOauthTagFilter.length > 0) {
      const selectedTags = new Set(providerOauthTagFilter.map(normalizeTag));
      result = result.filter((account) =>
        (account.tags || [])
          .map(normalizeTag)
          .some((tag) => selectedTags.has(tag)),
      );
    }
    result.sort((a, b) => {
      if (providerOauthSortBy === "created_at") {
        const diff = b.created_at - a.created_at;
        return providerOauthSortDirection === "desc" ? diff : -diff;
      }
      if (providerOauthSortBy === "last_used") {
        const diff = b.last_used - a.last_used;
        return providerOauthSortDirection === "desc" ? diff : -diff;
      }
      if (providerOauthSortBy === "plan") {
        const diff = resolvePresentation(a).planLabel.localeCompare(
          resolvePresentation(b).planLabel,
        );
        return providerOauthSortDirection === "desc" ? -diff : diff;
      }
      const diff = resolvePresentation(a).displayName.localeCompare(
        resolvePresentation(b).displayName,
      );
      return providerOauthSortDirection === "desc" ? -diff : diff;
    });
    return result;
  }, [
    normalizeTag,
    providerOauthEligibleAccounts,
    providerOauthFilterTypes,
    providerOauthSearchQuery,
    providerOauthSortBy,
    providerOauthSortDirection,
    providerOauthTagFilter,
    resolvePlanKey,
    resolvePresentation,
  ]);

  const providerOauthPagination = usePagination({
    items: providerOauthFilteredAccounts,
    storageKey: buildPaginationPageSizeStorageKey("CodexProviderOAuthBinding"),
    pageSizeOptions: OAUTH_BINDING_PAGE_SIZE_OPTIONS,
    defaultPageSize: OAUTH_BINDING_PAGE_SIZE_OPTIONS[0],
  });

  const handleProviderOauthBindingChange = useCallback(
    async (
      provider: CodexModelProvider,
      boundOauthAccountId: string | null,
    ) => {
      setProviderOauthSaving(true);
      setProviderOauthError("");
      setNotice(null);
      try {
        await updateCodexModelProvider(provider.id, {
          boundOauthAccountId,
        });
        await reloadProviders();
        setNotice({
          tone: "success",
          text: boundOauthAccountId
            ? t("codex.api.oauthBinding.saveSuccess", "OAuth 绑定已更新")
            : t("codex.api.oauthBinding.clearSuccess", "OAuth 绑定已解除"),
        });
        setProviderOauthPickerId(null);
      } catch (err) {
        setProviderOauthError(
          boundOauthAccountId
            ? t("codex.api.oauthBinding.saveFailed", {
                defaultValue: "OAuth 绑定失败：{{error}}",
                error: parseServiceError(err),
              })
            : t("codex.api.oauthBinding.clearFailed", {
                defaultValue: "解除 OAuth 绑定失败：{{error}}",
                error: parseServiceError(err),
              }),
        );
      } finally {
        setProviderOauthSaving(false);
      }
    },
    [parseServiceError, reloadProviders, t],
  );

  useDialogSession(providerOauthTarget?.id ?? null, () => {
    setProviderOauthError("");
    // Keep the saved ID even when OAuth account metadata has not arrived yet.
    setProviderOauthSelectedAccountId(providerOauthTarget?.boundOauthAccountId?.trim() ?? "");
    setProviderOauthSearchQuery("");
    setProviderOauthFilterTypes([]);
    setProviderOauthTagFilter([]);
    setProviderOauthSortBy("last_used");
    setProviderOauthSortDirection("desc");
  });

  useEffect(() => {
    if (!providerOauthTarget) return;
    providerOauthPagination.setCurrentPage(1);
  }, [
    providerOauthFilterTypes,
    providerOauthPagination.setCurrentPage,
    providerOauthSearchQuery,
    providerOauthSortBy,
    providerOauthSortDirection,
    providerOauthTagFilter,
    providerOauthTarget?.id,
  ]);

  const isCurrentProviderActive = useCallback(
    (
      provider: CodexModelProvider,
      targetInstance: InstanceProfile | null,
    ): boolean => {
      const targetInstanceId = targetInstance?.id ?? DEFAULT_INSTANCE_ID;
      if (lastEnabledProviderId === `${targetInstanceId}:${provider.id}`) {
        return true;
      }
      const normalizedProviderBaseUrl = normalizeCodexModelProviderBaseUrl(
        provider.baseUrl,
      );
      const selectedBindAccountId = targetInstance?.bindAccountId ?? null;
      const providerGatewayAccountId =
        selectedBindAccountId?.startsWith(CODEX_PROVIDER_GATEWAY_BIND_PREFIX)
          ? selectedBindAccountId.slice(CODEX_PROVIDER_GATEWAY_BIND_PREFIX.length)
          : null;

      if (
        selectedBindAccountId &&
        selectedBindAccountId !== CODEX_API_SERVICE_BIND_ID
      ) {
        if (providerGatewayAccountId) {
          const boundGatewayAccount = accounts.find(
            (account) => account.id === providerGatewayAccountId,
          );
          return (
            boundGatewayAccount?.auth_mode === "apikey" &&
            normalizeCodexModelProviderBaseUrl(
              boundGatewayAccount.api_base_url ?? "",
            ) === normalizedProviderBaseUrl
          );
        }
        const boundAccount = accounts.find(
          (account) => account.id === selectedBindAccountId,
        );
        return (
          boundAccount?.auth_mode === "apikey" &&
          normalizeCodexModelProviderBaseUrl(boundAccount.api_base_url ?? "") ===
            normalizedProviderBaseUrl
        );
      }

      const directActive =
        targetInstanceId === DEFAULT_INSTANCE_ID &&
        currentAccount?.auth_mode === "apikey" &&
        normalizeCodexModelProviderBaseUrl(currentAccount.api_base_url ?? "") ===
          normalizedProviderBaseUrl;
      if (directActive) return true;

      const gatewayAccountIds = new Set(
        localAccessState?.collection?.accountIds ?? [],
      );
      if (
        !localAccessState?.collection?.enabled ||
        gatewayAccountIds.size === 0 ||
        selectedBindAccountId !== CODEX_API_SERVICE_BIND_ID
      ) {
        return false;
      }
      return accounts.some((account) => {
        if (!gatewayAccountIds.has(account.id)) return false;
        if (account.auth_mode !== "apikey") return false;
        return (
          normalizeCodexModelProviderBaseUrl(resolveAccountUsageBaseUrl(account)) ===
          normalizedProviderBaseUrl
        );
      });
    },
    [
      accounts,
      currentAccount,
      lastEnabledProviderId,
      localAccessState,
    ],
  );

  const handleOpenInstanceConfig = useCallback(async (instanceId: string) => {
    setNotice(null);
    try {
      await openCodexInstanceConfigToml(instanceId);
    } catch (err) {
      setNotice({ tone: "error", text: t("instances.form.codexQuickConfig.openFailed", {
        error: parseServiceError(err),
      }) });
    }
  }, [parseServiceError, t]);

  async function handleOpenUninitializedInstance(instance: InstanceProfile) {
    if (openingInstanceId) return;
    setOpeningInstanceId(instance.id);
    setNotice(null);
    try {
      if (instance.running) {
        await openCodexInstanceWindow(instance.id);
      } else {
        await startCodexInstance(instance.id);
      }
      setRecheckInstanceOnFocus(true);
      await reloadCodexInstances();
    } catch (error) {
      setNotice({ tone: "error", text: t("messages.actionFailed", {
        action: t("common.open"),
        error: parseServiceError(error),
      }) });
    } finally {
      setOpeningInstanceId(null);
    }
  }

  const handleEnableProvider = useCallback(
    async (
      provider: CodexModelProvider,
      apiKey: CodexModelProviderApiKey,
      instanceId: string,
      instanceName: string,
    ) => {
      if (enablingProviderId) return;
      setNotice(null);
      setEnablingProviderId(provider.id);
      try {
        const endpoint = normalizeCodexModelProviderBaseUrl(provider.baseUrl);
        const linkedAccount = endpoint ? accounts.find(account =>
          isCodexApiKeyAccount(account) && account.openai_api_key?.trim() === apiKey.apiKey.trim() &&
          normalizeCodexModelProviderBaseUrl(account.api_base_url?.trim() || resolveAccountUsageBaseUrl(account)) === endpoint,
        ) : undefined;
        const effective = resolveCodexModelProviderForAccount(provider, apiKey.apiKey, linkedAccount);
        const presetId = resolveCodexApiProviderPresetId(provider.baseUrl);
        const isOpenAIOfficial = presetId === "openai_official";
        const wireApi = resolveProviderWireApi(provider);
        const account = await addCodexAccountWithApiKey(
          apiKey.apiKey,
          provider.baseUrl,
          isOpenAIOfficial ? "openai_builtin" : "custom",
          presetId === CODEX_API_PROVIDER_CUSTOM_ID ? provider.id : presetId,
          provider.name,
          effective.modelCatalog,
          effective.supportsVision === true,
          Object.fromEntries(
            Object.entries(effective.modelCapabilities ?? {}).map(([model, capability]) => [
              model,
              capability.supportsVision === true,
            ]),
          ),
          effective.visionRoutingModel,
          undefined,
          wireApi,
          provider.supportsWebsockets,
          undefined,
          effective.modelContextWindows,
          effective.authScheme,
        );
        prefetchCodexLaunchModels(account);
        await updateCodexApiKeyBoundOAuthAccount(
          account.id,
          provider.boundOauthAccountId?.trim() || null,
        );
        await fetchAccounts();
        await reloadCurrentAccount();
        await reloadLocalAccessState();
        await reloadCodexInstances();
        // 启用完成后进入与账号总览完全相同的 Codex 启动预览。
        setProviderLaunchPreview({
          provider: effective,
          account,
          instanceId: instanceId || DEFAULT_CODEX_INSTANCE_ID,
          instanceName,
        });
      } catch (err) {
        setNotice({
          tone: "error",
          text: t("codex.modelProviders.enableFailed", {
            defaultValue: "启用供应商失败：{{error}}",
            error: parseServiceError(err),
          }),
        });
      } finally {
        setEnablingProviderId(null);
      }
    },
    [
      accounts,
      enablingProviderId,
      fetchAccounts,
      parseServiceError,
      reloadCurrentAccount,
      reloadCodexInstances,
      reloadLocalAccessState,
      t,
    ],
  );

  /** 启动预览确认：与账号流程一致（DeepSeek 先选接入方式与模型），再绑定实例并按需启动。 */
  const executeProviderLaunchPreview = useCallback(
    async (
      launchAfterSwitch: boolean,
      launchOptions?: CodexLaunchPreviewLaunchOptions,
    ): Promise<boolean | { projectStateDeferred: true }> => {
      const preview = providerLaunchPreview;
      if (!preview) return false;
      setNotice(null);
      try {
        let account = preview.account;
        if (isCodexApiKeyAccount(account) && launchOptions?.providerAccessMode) {
          account = await updateAccountInstanceAccess(
            account.id,
            launchOptions.providerAccessMode,
            null,
            launchOptions.imageGenerationAccountIds,
            launchOptions.imageGenerationAccountModels,
          );
        }
        const presetId = resolveCodexApiProviderPresetId(preview.provider.baseUrl);
        const isOpenAIOfficial = presetId === "openai_official";
        const enableMode = resolveGatewayModeByWireApi(
          resolveProviderWireApi(preview.provider),
          presetId,
        );
        const fallbackBindId = isOpenAIOfficial || enableMode === "direct"
          ? account.id
          : buildCodexProviderGatewayBindId(account.id);
        const bindAccountId = resolveCodexProviderBindAccountId(account, fallbackBindId);
        let deferred = false;
        if (launchAfterSwitch) {
          const updated = await updateCodexInstance({
            instanceId: preview.instanceId,
            bindAccountId,
            followLocalAccount: false,
            deferBindAccountApplication: true,
          });
          await startCodexInstance(preview.instanceId, updated.launchMode === "cli"
            ? { expectedSwitchBinding: bindAccountId }
            : undefined);
        } else {
          deferred = await switchInstanceAccount(preview.instanceId, bindAccountId);
        }
        await reloadCurrentAccount();
        await reloadLocalAccessState();
        await reloadCodexInstances();
        setLastEnabledProviderId(`${preview.instanceId}:${preview.provider.id}`);
        if (deferred) return { projectStateDeferred: true };
        setProviderLaunchPreview(null);
        if (launchAfterSwitch) {
          setNotice({
            tone: "success",
            text: t("codex.modelProviders.enableSuccess", {
              defaultValue: "已启用 {{name}}，并启动 {{instance}}。",
              name: preview.provider.name,
              instance: preview.instanceName,
            }),
          });
        }
        return true;
      } catch (err) {
        if (!launchAfterSwitch) throw err;
        setNotice({
          tone: "error",
          text: t("codex.modelProviders.enableFailed", {
            defaultValue: "启用供应商失败：{{error}}",
            error: parseServiceError(err),
          }),
        });
        return false;
      }
    },
    [
      parseServiceError,
      providerLaunchPreview,
      reloadCurrentAccount,
      reloadCodexInstances,
      reloadLocalAccessState,
      t,
      updateAccountInstanceAccess,
    ],
  );

  const providerUsageInFlight = useRef(new Set<string>());
  const refreshProviderUsage = useCallback(
    async (provider: CodexModelProvider, apiKey?: CodexModelProviderApiKey | null) => {
      if (!apiKey || !canShowCodexProviderBalance(relayBalanceDisabled, provider.baseUrl, providerUsageMap[provider.id]?.summary?.mode)) return;
      const usageConfig = resolveOpenAIUsageConfig(provider, apiKey.apiKey);
      const sourceBinding = usageConfig?.binding ?? customProviderUsageBinding(provider);
      if (isOpenAIOfficialUsageUrl(provider.baseUrl) && !usageConfig) return;
      const queryId = sourceBinding ? `${provider.id}:${sourceBinding}` : provider.id;
      if (providerUsageInFlight.current.has(queryId)) return;
      providerUsageInFlight.current.add(queryId);
      setProviderUsageMap((previous) => ({
        ...previous,
        [provider.id]: {
          ...previous[provider.id],
          loading: true,
          sourceBinding,
          summary: previous[provider.id]?.sourceBinding === sourceBinding ? previous[provider.id]?.summary : undefined,
          error: undefined,
          unavailable: false,
        },
      }));
      try {
        const summary = await queryCodexModelProviderUsage({
          baseUrl: provider.baseUrl,
          apiKey: apiKey.apiKey,
          usageApiKey: usageConfig?.apiKey,
          integrationType: provider.integrationType ?? null,
          customUsage: provider.customUsage,
        });
        if (
          (summary.mode === "sub2api" || summary.mode === "new_api") &&
          summary.mode !== provider.integrationType
        ) {
          await saveCodexModelProviderDetectedIntegrationType(provider.id, summary.mode);
          await reloadProviders();
        }
        setProviderUsageMap((previous) => previous[provider.id]?.sourceBinding !== sourceBinding ? previous : ({
          ...previous,
          [provider.id]: { loading: false, sourceBinding, summary, updatedAt: Date.now() },
        }));
      } catch (err) {
        const errorMessage = parseServiceError(err);
        const unavailable =
          errorMessage.includes("PROVIDER_USAGE_DETECT_FAILED") ||
          errorMessage.includes("PROVIDER_USAGE_HTTP_404") ||
          errorMessage.includes("PROVIDER_USAGE_TYPE_UNSUPPORTED");
        setProviderUsageMap((previous) => previous[provider.id]?.sourceBinding !== sourceBinding ? previous : ({
          ...previous,
          [provider.id]: isRelayBalanceDisabledError(err) ? { ...previous[provider.id], loading: false } : {
            loading: false,
            sourceBinding,
            summary: previous[provider.id]?.summary,
            error: unavailable ? undefined : errorMessage,
            unavailable,
            updatedAt: Date.now(),
          },
        }));
      } finally {
        providerUsageInFlight.current.delete(queryId);
      }
    },
    [parseServiceError, providerUsageMap, relayBalanceDisabled, reloadProviders],
  );

  useEffect(() => {
    const reload = (event: Event) => {
      const { providerId, apiKeyId, binding } = (event as CustomEvent<{ providerId: string; apiKeyId: string; binding: string }>).detail;
      const prefix = `${providerId}:${apiKeyId}:`;
      void reloadProviders().then(() => setProviderUsageMap(previous => Object.fromEntries(
        Object.entries(previous).map(([id, state]) => [id, state.sourceBinding?.startsWith(prefix) && state.sourceBinding !== binding ? { loading: false } : state]),
      )));
    };
    window.addEventListener(OPENAI_USAGE_CONFIG_CHANGED_EVENT, reload);
    return () => window.removeEventListener(OPENAI_USAGE_CONFIG_CHANGED_EVENT, reload);
  }, [reloadProviders]);

  useEffect(() => {
    for (const provider of providers) {
      const key = getSelectedProviderApiKey(provider);
      const config = key && resolveOpenAIUsageConfig(provider, key.apiKey);
      const state = providerUsageMap[provider.id];
      if (config && !state?.loading && state?.sourceBinding !== config.binding) void refreshProviderUsage(provider, key);
    }
  }, [providers, getSelectedProviderApiKey, providerUsageMap, refreshProviderUsage]);

  const refreshAllProviderUsage = useCallback(async () => {
    if (providerUsageRefreshingAll) return;
    const refreshTargets = providers
      .map((provider) => ({
        provider,
        apiKey: getSelectedProviderApiKey(provider),
      }))
      .filter(
        (item): item is {
          provider: CodexModelProvider;
          apiKey: CodexModelProviderApiKey;
        } => Boolean(item.apiKey) && canShowCodexProviderBalance(relayBalanceDisabled, item.provider.baseUrl, providerUsageMap[item.provider.id]?.summary?.mode),
      );
    if (refreshTargets.length === 0) return;
    setProviderUsageRefreshingAll(true);
    try {
      await Promise.all(
        refreshTargets.map(({ provider, apiKey }) =>
          refreshProviderUsage(provider, apiKey),
        ),
      );
    } finally {
      setProviderUsageRefreshingAll(false);
    }
  }, [
    getSelectedProviderApiKey,
    providerUsageRefreshingAll,
    providerUsageMap,
    providers,
    relayBalanceDisabled,
    refreshProviderUsage,
  ]);

  const formatUsageMoney = useCallback(
    (value?: number | null, unit?: string | null): string =>
      formatModelProviderUsageMoney(value ?? undefined, unit ?? undefined),
    [],
  );

  const formatUsageQuotaValue = useCallback(
    (
      summary: CodexModelProviderUsageSummary | undefined,
      value?: number | null,
    ): string => {
      if (summary?.quotaUnlimited === true) {
        return t("codex.modelProviders.usage.unlimitedQuota", "无限额度");
      }
      return formatUsageMoney(value, summary?.unit);
    },
    [formatUsageMoney, t],
  );

  const formatUsageDetailLabel = useCallback(
    (key: string, fallback: string): string => {
      const labels: Record<string, string> = {
        modelName: t("common.codexUsage.model"),
        intervalRemaining: t("codex.modelProviders.usage.fields.intervalRemaining"),
        intervalLimit: t("codex.modelProviders.usage.fields.intervalLimit"),
        intervalRemainingPercent: t("codex.modelProviders.usage.fields.intervalRemainingPercent"),
        intervalExpiresAt: t("codex.modelProviders.usage.fields.intervalExpiresAt"),
        weeklyRemaining: t("codex.modelProviders.usage.fields.weeklyRemaining"),
        weeklyLimit: t("codex.modelProviders.usage.fields.weeklyLimit"),
        weeklyRemainingPercent: t("codex.modelProviders.usage.fields.weeklyRemainingPercent"),
        weeklyExpiresAt: t("codex.modelProviders.usage.fields.weeklyExpiresAt"),
        dailyLimit: t("common.apiBudget.dailyLimit"),
        dailyRemaining: `${t("common.apiBudget.daily")} · ${t("codex.modelProviders.usage.fields.remaining")}`,
        dailyExpiresAt: `${t("common.apiBudget.daily")} · ${t("common.apiBudget.resetsAt")}`,
        monthlyRemainingPercent: `${t("common.apiBudget.monthly")} · ${t("codex.modelProviders.usage.fields.remaining")} (%)`,
        monthlyExpiresAt: `${t("common.apiBudget.monthly")} · ${t("common.apiBudget.resetsAt")}`,
        status: t("codex.modelProviders.usage.fields.status", "状态"),
        planName: t("codex.modelProviders.usage.fields.planName", "订阅"),
        remaining: t("codex.modelProviders.usage.fields.remaining", "剩余额度"),
        balance: t("codex.modelProviders.usage.fields.balance", "余额"),
        quotaUnlimited: t(
          "codex.modelProviders.usage.fields.quotaUnlimited",
          "无限额度",
        ),
        todayRequests: t(
          "codex.modelProviders.usage.fields.todayRequests",
          "今日请求",
        ),
        todayTokens: t(
          "codex.modelProviders.usage.fields.todayTokens",
          "今日 Token",
        ),
        todayCost: t("codex.modelProviders.usage.fields.todayCost", "今日消耗"),
        totalRequests: t(
          "codex.modelProviders.usage.fields.totalRequests",
          "累计请求",
        ),
        totalTokens: t(
          "codex.modelProviders.usage.fields.totalTokens",
          "累计 Token",
        ),
        totalCost: t("codex.modelProviders.usage.fields.totalCost", "累计消耗"),
        hardLimitUsd: t(
          "codex.modelProviders.usage.fields.hardLimitUsd",
          "硬额度",
        ),
        softLimitUsd: t(
          "codex.modelProviders.usage.fields.softLimitUsd",
          "软额度",
        ),
        systemHardLimitUsd: t(
          "codex.modelProviders.usage.fields.systemHardLimitUsd",
          "系统额度",
        ),
        accessUntil: t("codex.modelProviders.usage.fields.accessUntil", "可用至"),
        expiresAt: t("codex.modelProviders.usage.fields.expiresAt", "过期时间"),
        totalGranted: t(
          "codex.modelProviders.usage.fields.totalGranted",
          "授予额度",
        ),
        totalAvailable: t(
          "codex.modelProviders.usage.fields.totalAvailable",
          "可用额度",
        ),
        modelLimitsEnabled: t(
          "codex.modelProviders.usage.fields.modelLimitsEnabled",
          "模型限制",
        ),
        totalUsage: t("codex.modelProviders.usage.fields.totalUsage", "累计消耗"),
        isAvailable: t("codex.modelProviders.usage.fields.isAvailable"),
        currency: t("codex.modelProviders.usage.fields.currency"),
        totalBalance: t("codex.modelProviders.usage.fields.totalBalance", "总余额"),
        grantedBalance: t("codex.modelProviders.usage.fields.grantedBalance", "赠金余额"),
        toppedUpBalance: t("codex.modelProviders.usage.fields.toppedUpBalance", "充值余额"),
      };
      return labels[key] ?? fallback;
    },
    [t],
  );

  const formatUsageDetailValue = useCallback(
    (item: { key: string; value: string }, unit?: string | null): string => {
      const raw = item.value.trim();
      const numeric = Number(raw);
      if (
        Number.isFinite(numeric) &&
        (item.key.includes("Tokens") ||
          item.key === "todayTokens" ||
          item.key === "totalTokens")
      ) {
        return numeric.toLocaleString("en-US");
      }
      if (Number.isFinite(numeric) && item.key === "accessUntil") {
        return numeric > 0 ? formatDateTime(numeric * 1000) : "-";
      }
      if (Number.isFinite(numeric) && item.key === "expiresAt") {
        return numeric > 0 ? formatDateTime(numeric * 1000) : "-";
      }
      if (
        Number.isFinite(numeric) &&
        ["intervalExpiresAt", "dailyExpiresAt", "weeklyExpiresAt", "monthlyExpiresAt"].includes(item.key)
      ) {
        return numeric > 0 ? formatDateTime(numeric * 1000) : "-";
      }
      if (
        item.key === "quotaUnlimited" ||
        item.key === "modelLimitsEnabled" ||
        item.key === "isAvailable"
      ) {
        if (raw === "true") return t("codex.modelProviders.usage.booleanTrue", "是");
        if (raw === "false") return t("codex.modelProviders.usage.booleanFalse", "否");
      }
      if (
        Number.isFinite(numeric) &&
        [
          "remaining",
          "balance",
          "todayCost",
          "totalCost",
          "hardLimitUsd",
          "softLimitUsd",
          "systemHardLimitUsd",
          "totalBalance",
          "grantedBalance",
          "toppedUpBalance",
        ].includes(item.key)
      ) {
        return formatUsageMoney(numeric, unit);
      }
      if (Number.isFinite(numeric) && ["totalGranted", "totalAvailable"].includes(item.key)) {
        return formatUsageMoney(numeric, unit);
      }
      if (Number.isFinite(numeric) && item.key === "totalUsage") {
        return formatUsageMoney(numeric / 100, unit);
      }
      if (
        Number.isFinite(numeric) &&
        (item.key.includes("Requests") ||
          item.key === "todayRequests" ||
          item.key === "totalRequests")
      ) {
        return numeric.toLocaleString("en-US");
      }
      return raw || "-";
    },
    [formatUsageMoney, t],
  );

  const providerLaunchAccount = useMemo(() => {
    if (!providerLaunchPreview) return null;
    return (
      accounts.find((item) => item.id === providerLaunchPreview.account.id) ??
      providerLaunchPreview.account
    );
  }, [accounts, providerLaunchPreview]);
  const providerLaunchAccountLabel = providerLaunchAccount
    ? resolvePresentation(providerLaunchAccount).displayName ||
      providerLaunchAccount.email ||
      providerLaunchAccount.id
    : "";
  const providerLaunchInstanceLabel = providerLaunchPreview
    ? launchPreviewInstanceOptions.find(
        (item) => item.value === providerLaunchPreview.instanceId,
      )?.label ||
      getInstanceName(resolveInstanceById(providerLaunchPreview.instanceId))
    : t("codex.modelProviders.instance.default", "默认实例");

  /** 启动预览里的 OAuth 绑定状态（仅 API Key 账号展示）。 */
  const providerLaunchOAuthBinding = useMemo(() => {
    if (!providerLaunchAccount || !isCodexApiKeyAccount(providerLaunchAccount)) {
      return null;
    }
    const boundAccount =
      resolveAccountBoundOAuthAccount?.(providerLaunchAccount) ?? null;
    return {
      boundAccountLabel: boundAccount
        ? maskAccountText(
            boundAccount.account_name || boundAccount.email || boundAccount.id,
          )
        : null,
      needsReauth: Boolean(boundAccount?.requires_reauth),
      reauthDescription: boundAccount?.reauth_reason?.trim() || null,
    };
  }, [maskAccountText, providerLaunchAccount, resolveAccountBoundOAuthAccount]);

  // 与账号总览共用同一个 Codex 启动预览弹框。
  const providerLaunchDialog = providerLaunchPreview && providerLaunchAccount ? (
    <CodexLaunchPreviewModal
      account={providerLaunchAccount}
      accountLabel={providerLaunchAccountLabel}
      summary={resolveLaunchPreviewSummary?.(providerLaunchAccount)}
      actions={resolveLaunchPreviewActions?.(providerLaunchAccount)}
      oauthBinding={providerLaunchOAuthBinding}
      onBindOAuth={
        onBindOAuth ? () => onBindOAuth(providerLaunchAccount) : undefined
      }
      onReauthorizeOAuth={
        providerLaunchOAuthBinding?.needsReauth && onReauthorizeOAuth
          ? () => onReauthorizeOAuth(providerLaunchAccount)
          : undefined
      }
      instanceId={providerLaunchPreview.instanceId}
      instanceLabel={providerLaunchInstanceLabel}
      instanceOptions={launchPreviewInstanceOptions}
      onInstanceChange={(nextInstanceId) => {
        setProviderLaunchPreview((prev) =>
          prev
            ? {
                ...prev,
                instanceId: nextInstanceId,
                instanceName:
                  launchPreviewInstanceOptions.find(
                    (item) => item.value === nextInstanceId,
                  )?.label || prev.instanceName,
              }
            : prev,
        );
      }}
      onClose={() => setProviderLaunchPreview(null)}
      onExecute={executeProviderLaunchPreview}
    />
  ) : null;
  return {
    accounts,
    accountEditor, setAccountEditor, editorModelKeyId, selectEditorModelKey, selectAccountEditorProvider,
    apiKeyPickerProviderId,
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
    closeModal,
    currentEditingProvider,
    providerLaunchDialog,
    displayInstances,
    deletingProviders,
    deletingProviderIds,
    draggedProviderCustomSortId,
    editingApiKey,
    enablingProviderId,
    error,
    existingApiKeySearchQuery,
    filteredProviderBatchTestRecords,
    filteredProviderIds,
    filteredProviders,
    form,
    formatDateTime,
    formatDurationMs,
    formatProviderBatchTestErrorMessage,
    formatUsageDetailLabel,
    formatUsageDetailValue,
    formatUsageQuotaValue,
    formError,
    getInstanceName,
    getProviderInstanceId,
    getSelectedProviderApiKey,
    handleBatchDeleteProviders,
    handleDeleteApiKey,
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
    handleRenameApiKey,
    handleSaveApiKeyEdit,
    handleSaveProvider,
    handleSelectPresetEndpoint,
    handleSelectProviderPreset,
    handleSelectSponsorTemplate,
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
    moveProviderCustomSortProvider,
    mutateForm,
    notice,
    openingInstanceId,
    openBatchTestModal,
    openProviderPelican,
    openCreateModal,
    openEditModal,
    parseModelCatalogText,
    pickerSearchQuery,
    previewPaths,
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
    providers,
    providerSortBy: providerTestOrder ? "test_result" as const : providerSortBy,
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
    resolveEnableModePreferenceForWireApi,
    resolveInstanceById,
    resolvePresentation,
    resolveProviderApiKeyLabel,
    resolveProviderWireApi,
    saving,
    searchQuery,
    selectedPreset,
    selectedPresetId,
    selectedProviderApiKeyMap,
    selectedProviderIds,
    selectedProviderOauthAccount,
    selectedSponsorTemplate,
    selectedSponsorTemplateId,
    selectFailedBatchTestResults,
    setApiKeyPickerProviderId,
    setBatchTestFilter,
    setBatchTestModelCustom,
    setBatchTestModelId,
    setBatchTestSearchQuery,
    setBatchTestStep,
    setEditingApiKey,
    setExistingApiKeySearchQuery,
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
    showModal,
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
  };
}

/** 组合业务 Controller 与独立 View，保持原组件公开调用入口不变。 */
export function CodexModelProviderManager(props: CodexModelProviderManagerProps) {
  const controller = useCodexModelProviderManagerController(props);
  return <>
    {(props.active ?? true) && <CodexModelProviderManagerView {...controller} />}
    <CodexModelProviderEditor {...controller} />
  </>;
}
