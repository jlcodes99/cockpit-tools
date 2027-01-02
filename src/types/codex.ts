import { isOpenAIOfficialUsageAccount } from "../utils/openaiOfficialUsage";
import getAntigravityTierBadge from "../utils/antigravityTier.mjs";
import { getCodebuddySuiteSnapshotPlanBadge } from "../presentation/codebuddyPlanBadge";

export type CodexApiProviderMode = "openai_builtin" | "custom";
export type CodexProviderWireApi = "responses" | "chat_completions" | "anthropic";

export interface CodexApiModelMapping {
  client_model: string;
  upstream_model: string;
}

export interface CodexExperimentalModelDefinition {
  model_id: string;
  display_name: string;
  /** undefined follows the official model reasoning levels; otherwise custom multi-select. */
  reasoning_efforts?: CodexReasoningEffort[];
  default_reasoning_effort?: CodexReasoningEffort;
  ultra_reasoning_effort?: CodexReasoningEffort;
  /** Omitted values follow the model catalog metadata. */
  context_window?: number;
  auto_compact_token_limit?: number;
}

export interface CodexModelConfigApiService {
  routingStrategy?: import('./codexLocalAccess').CodexLocalAccessRoutingStrategy;
  modelPricings: import('./codexLocalAccess').CodexLocalAccessModelPricing[];
  modelAliases: import('./codexLocalAccess').CodexLocalAccessModelAlias[];
  accountModelRules: import('./codexLocalAccess').CodexLocalAccessAccountModelRule[];
  customRoutingRules: import('./codexLocalAccess').CodexLocalAccessCustomRoutingRule[];
  excludedModels: string[];
}

export interface CodexModelConfigDocument {
  schema: 'cockpit-tools.codex-model-config';
  version: 1;
  models: CodexExperimentalModelDefinition[];
  defaultModelId?: string | null;
  apiService?: CodexModelConfigApiService;
}

export interface CodexModelConfigImportEntry {
  section: 'models' | 'defaultModel' | 'prices' | 'aliases' | 'accountRules' | 'routing' | 'exclusions' | 'apiService';
  id: string;
  action: 'added' | 'updated' | 'conflict' | 'skipped' | 'error';
  errorCode?: string;
}

export interface CodexModelConfigImportPreview {
  revision: string;
  entries: CodexModelConfigImportEntry[];
  added: string[];
  updated: string[];
  conflicts: string[];
  skipped: string[];
  errors: string[];
  committed: number;
  models: CodexExperimentalModelDefinition[];
  defaultModelId: string | null;
}

export type CodexReasoningEffort = 'low' | 'medium' | 'high' | 'xhigh' | 'max' | 'ultra';

export interface CodexQuickConfig {
  context_window_1m: boolean;
  auto_compact_token_limit: number;
  detected_model_context_window?: number;
  detected_auto_compact_token_limit?: number;
  experimental_model_catalog_enabled: boolean;
  /** Access modes in which the launch target owns its picker, independent of the live profile. */
  preview_account_catalog_modes?: ('default' | 'direct' | 'gateway' | 'cdp')[];
  experimental_model_catalog_source?: 'instance' | 'account' | 'native' | 'pending';
  experimental_model_catalog_available: boolean;
  experimental_model_catalog_unavailable_reason?: "catalog_conflict";
  experimental_model_catalog_conflict?: string;
  experimental_model_catalog_models: CodexExperimentalModelDefinition[];
  experimental_model_catalog_default_model_id?: string | null;
  experimental_model_catalog_reset_models: CodexExperimentalModelDefinition[];
  experimental_model_catalog_reset_default_model_id?: string | null;
  /** Official Codex experimental context management; absent/false follows the official default. */
  context_management_experimental_mode: boolean;
}

export type CodexAppSpeed = "standard" | "fast" | "ultrafast";
export type CodexFingerprintMode = "off" | "device" | "session" | "full";

export interface CodexAppSpeedConfig {
  speed: CodexAppSpeed;
  globalStatePath: string;
}

/** Codex 账号数据 */
export interface CodexAccount {
  /** Fixed error code on a safe proxy target projection; never a credential URL. */
  egress_proxy_error?: string | null;
  egress_proxy_legacy_bound?: boolean;
  usage_updated_at?: number | null;
  id: string;
  email: string;
  auth_mode?: string;
  openai_api_key?: string;
  api_base_url?: string;
  api_provider_mode?: CodexApiProviderMode;
  api_provider_id?: string;
  api_provider_name?: string;
  api_model_catalog?: string[];
  api_model_context_windows?: Record<string, number>;
  api_model_mappings?: CodexApiModelMapping[];
  api_sync_model_catalog_to_codex?: boolean;
  api_wire_api?: CodexProviderWireApi | null;
  api_auth_scheme?: "x-api-key" | "bearer" | null;
  api_supports_websockets?: boolean;
  api_responses_tools?: "auto" | "search" | "code_mode_only";
  api_supports_vision?: boolean;
  api_model_vision_support?: Record<string, boolean>;
  api_model_audio_support?: Record<string, boolean>;
  api_vision_routing_model?: string | null;
  api_instance_access_mode?: "gateway" | "direct" | "cdp" | string | null;
  api_startup_model?: string | null;
  /** 网关模式下用于生图转发的 OAuth / 图片 API Key 账号池。 */
  api_image_generation_account_ids?: string[] | null;
  api_image_generation_account_models?: Record<string, string> | null;
  bound_oauth_account_id?: string | null;
  /** Linked provider account reference only; never contains the source credentials. */
  api_credential_kind?: string | null;
  api_credential_ref?: string | null;
  /** Grok 供应商账号绑定的 Grok 平台账号 ID：上游凭据来自该 Grok 账号（OAuth）。 */
  upstream_grok_account_id?: string | null;
  user_id?: string;
  plan_type?: string;
  /** View-only subscription badge copied from an explicitly linked source. Never credentials or quota. */
  service_source_plan_badge?: CodexPlanBadgePresentation;
  /** Display-only source status for API pool health, never used for routing. */
  service_source_issue?: "auth" | "quota" | "cooldown" | "unavailable" | "unconfirmed";
  /** Health reporting only: absent in desktop mode; false means no CLI binding. */
  service_source_cli_bound?: boolean;
  /** Backend-owned historical service attribution; display only, never route authorization. */
  api_service_source_account_id?: string;
  subscription_active_until?: string;
  subscription_query_last_attempt_at?: number;
  subscription_query_last_success_at?: number;
  subscription_query_next_retry_at?: number;
  subscription_query_last_error?: string;
  auth_file_plan_type?: string;
  account_id?: string;
  organization_id?: string;
  agent_identity?: CodexAgentIdentity;
  account_name?: string;
  account_structure?: string;
  account_note?: string;
  auto_switch_thresholds?: [number, number];
  /** 账号级出口代理；留空时使用现有全局/API 服务代理。 */
  egress_proxy_url?: string | null;
  /** Explicit direct mode; absent on older accounts means follow existing defaults. */
  egress_proxy_disabled?: boolean;
  egress_proxy_client_defaults?: boolean;
  /** Backend-provided safe proxy metadata; never contains credentials. */
  egress_proxy?: { protocol: string; server?: string; port?: number; name?: string; sourceName?: string; sourceId?: string; itemId?: string; groupId?: string | null; selectedName?: string | null; selections?: Record<string, string>; hasAuth?: boolean } | null;
  /** Legacy import/export metadata; no longer changes outgoing requests. */
  codex_fingerprint_mode?: CodexFingerprintMode;
  /** Legacy backup metadata; no longer restricts clients or reaches the sidecar. */
  codex_cli_only?: boolean;
  /** Legacy backup metadata; no longer grants client-policy exceptions. */
  codex_cli_only_allow_app_server?: boolean;
  two_factor_secret?: string;
  account_password?: string;
  phone_number?: string;
  mail_url?: string;
  app_speed?: CodexAppSpeed;
  tokens: CodexTokens;
  token_generation?: number;
  token_updated_at?: number;
  token_source_mode?: string;
  authorization_status?: string | null;
  requires_reauth?: boolean;
  reauth_reason?: string;
  quota?: CodexQuota;
  team_quota_history?: {
    user_id: string;
    account_id: string;
    observed_at: number;
    hourly_reset_time?: number | null;
    weekly_reset_time?: number | null;
    hourly_percentage?: number | null;
    weekly_percentage?: number | null;
  };
  quota_error?: CodexQuotaErrorInfo;
  tags?: string[];
  /** 置顶账号：仅影响展示顺序，不影响路由或调用优先级。 */
  pinned?: boolean;
  created_at: number;
  last_used: number;
  last_switched_at?: number | null;
}

export interface CodexAccountNoteUpdate {
  switchThresholds?: "global" | { custom: [number, number] };
  note?: string;
  twoFactorSecret?: string;
  accountPassword?: string;
  phoneNumber?: string;
  mailUrl?: string;
  chatgptAccountId?: string;
}

export function isStandardCodexOAuthAccount(account?: CodexAccount | null): boolean {
  if (!account || isCodexApiKeyAccount(account)) return false;
  if (isCodexAgentIdentityAccount(account) || isCodexWebSessionAccount(account)) return false;
  if (isCodexPendingOAuthAccount(account)) return false;
  const accessToken = account.tokens?.access_token?.trim() || "";
  const hasRefreshToken = Boolean(account.tokens?.refresh_token?.trim());
  const hasIdToken = Boolean(account.tokens?.id_token?.trim());
  return Boolean(accessToken) && !accessToken.startsWith("at-") && (hasRefreshToken || hasIdToken);
}

export interface CodexBatchDeleteError {
  accountId: string;
  error: string;
}

export type CodexBatchDeleteStatusState =
  | 'running'
  | 'paused'
  | 'completed'
  | 'failed';

export interface CodexBatchDeleteJobStatus {
  jobId: string;
  status: CodexBatchDeleteStatusState;
  total: number;
  completed: number;
  failed: number;
  errors: CodexBatchDeleteError[];
}

export interface CodexQuotaErrorInfo {
  code?: string;
  message: string;
  timestamp: number;
}

/** Codex Token 数据 */
export interface CodexTokens {
  id_token: string;
  access_token: string;
  refresh_token?: string;
}

export interface CodexAgentIdentity {
  agent_runtime_id: string;
  agent_private_key: string;
  task_id?: string;
  account_id: string;
  chatgpt_user_id: string;
  email?: string;
  plan_type?: string;
  chatgpt_account_is_fedramp?: boolean;
}

export function isCodexAgentIdentityAccount(account?: CodexAccount | null): boolean {
  return Boolean(account?.agent_identity?.agent_runtime_id?.trim());
}

/** ChatGPT Web Session 导入账号：仅支持查看额度，不可启动/切号/加入 API。 */
export function isCodexWebSessionAccount(account?: CodexAccount | null): boolean {
  return (account?.token_source_mode || "").trim() === "chatgpt_web_session";
}

/** Codex 配额数据 */
export interface CodexQuota {
  /** 5小时配额百分比 (0-100) */
  hourly_percentage: number;
  /** 5小时配额重置时间 (Unix timestamp) */
  hourly_reset_time?: number;
  /** 主窗口时长（分钟） */
  hourly_window_minutes?: number;
  /** 主窗口是否存在（接口返回） */
  hourly_window_present?: boolean;
  /** 主窗口百分比的观测时刻 (Unix 秒)；部分更新只推进被观测窗口 */
  hourly_observed_at?: number | null;
  /** 周配额百分比 (0-100) */
  weekly_percentage: number;
  /** 周配额重置时间 (Unix timestamp) */
  weekly_reset_time?: number;
  /** 次窗口时长（分钟） */
  weekly_window_minutes?: number;
  /** 次窗口是否存在（接口返回） */
  weekly_window_present?: boolean;
  /** 次窗口百分比的观测时刻 (Unix 秒)；部分更新只推进被观测窗口 */
  weekly_observed_at?: number | null;
  /** 主动重置次数（rate-limit reset credits） */
  reset_credits_available?: number;
  /** 主动重置明细（rate-limit reset credits） */
  reset_credits?: CodexResetCredit[];
  /** 最近一张可用主动重置次数的到期时间 (Unix timestamp) */
  reset_credits_next_expires_at?: number;
  /** 原始响应数据 */
  raw_data?: unknown;
}

export interface CodexMonthlyCreditUsage {
  used?: number;
  total?: number;
  remaining?: number;
  remainingPercent?: number;
  balance?: string;
  unlimited?: boolean;
  resetTime?: number;
}

export interface CodexResetCredit {
  id?: string;
  status?: string;
  reset_type?: string;
  granted_at?: number;
  expires_at?: number;
  redeemed_at?: number;
  raw_status?: string;
}

export interface CodexResetCreditsSnapshot {
  available_count?: number;
  credits: CodexResetCredit[];
  next_expires_at?: number;
}

export interface CodexResetCreditConfirmation {
  snapshot: CodexResetCreditsSnapshot | null;
  credit_ids: string[];
  retry: boolean;
  confirmed_card: { expires_at: number | null } | null;
}

export type CodexResetRedemptionOutcome = 'redeemed' | 'creditUnavailable' | 'selectionChanged' | 'receiptMismatch';

const COCKPIT_API_BASE_URL = "https://chongcodex.cn/v1";

function normalizeCodexApiBaseUrlForMatch(rawValue?: string | null): string {
  const trimmed = (rawValue || "").trim();
  if (!trimmed) return "";
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return "";
    }
    return `${parsed.origin}${parsed.pathname}`
      .replace(/\/+$/, "")
      .toLowerCase();
  } catch {
    return "";
  }
}

export function isCodexCockpitApiBaseUrl(rawValue?: string | null): boolean {
  return (
    normalizeCodexApiBaseUrlForMatch(rawValue) ===
    normalizeCodexApiBaseUrlForMatch(COCKPIT_API_BASE_URL)
  );
}

export interface CodexWorkspace {
  id: string;
  title: string;
  role?: string;
  is_default?: boolean;
}

export interface CodexAuthMetadata {
  chatgptAccountId?: string;
  authProvider?: string;
  userId?: string;
  workspaces: CodexWorkspace[];
}

export interface CodexCodeReviewQuotaMetric {
  percentage: number;
  label: string;
  resetTime?: number;
}

export interface CodexAdditionalQuotaWindow {
  id: string;
  label: string;
  percentage: number;
  resetTime?: number;
  windowMinutes?: number;
  limitName: string;
  limitLabel: string;
  meteredFeature: string;
  windowKind: "primary" | "secondary";
  sourceIndex: number;
  allowed?: boolean;
  limitReached?: boolean;
}

export interface CodexInstanceThreadSyncItem {
  instanceId: string;
  instanceName: string;
  addedThreadCount: number;
  updatedThreadCount: number;
  backupDir?: string | null;
}

export interface CodexInstanceThreadSyncSummary {
  instanceCount: number;
  threadUniverseCount: number;
  mutatedInstanceCount: number;
  totalSyncedThreadCount: number;
  totalAddedThreadCount: number;
  totalUpdatedThreadCount: number;
  items: CodexInstanceThreadSyncItem[];
  backupDirs: string[];
  message: string;
}

export interface CodexSessionVisibilityRepairItem {
  instanceId: string;
  instanceName: string;
  targetProvider: string;
  changedRolloutFileCount: number;
  updatedSqliteRowCount: number;
  updatedSqliteTimestampRowCount: number;
  addedSessionIndexEntryCount: number;
  updatedSessionIndexEntryCount: number;
  insertedCatalogRowCount: number;
  removedCatalogRowCount: number;
  updatedGlobalStateEntryCount: number;
  skippedRolloutFileCount: number;
  skippedSqliteFile: boolean;
  metadataRebuildFailed: boolean;
  backupDir?: string | null;
  running: boolean;
  historyProjectionCount?: number;
}

export type CodexSessionVisibilityRepairMode = 'quick' | 'deep' | 'history' | 'projects';
export type CodexAutomaticSessionRepair = 'off' | 'index_only' | 'quick';
export type CodexSessionVisibilityAutoRepairMode =
  | 'legacy_before_4eb75d96'
  | 'legacy_4eb75d96'
  | 'current';

export type CodexSessionVisibilityRepairProviderSource = 'config' | 'rollout' | 'sqlite';

export interface CodexSessionVisibilityRepairProviderOption {
  id: string;
  sources: CodexSessionVisibilityRepairProviderSource[];
  isDefault: boolean;
}

export interface CodexSessionVisibilityRepairProviderList {
  defaultProvider: string;
  providers: CodexSessionVisibilityRepairProviderOption[];
}

export interface CodexSessionVisibilityRepairInstanceOption {
  id: string;
  name: string;
  userDataDir: string;
  currentProvider: string;
  isDefault: boolean;
  running: boolean;
}

export interface CodexSessionVisibilityRepairInstanceList {
  defaultInstanceId: string;
  instances: CodexSessionVisibilityRepairInstanceOption[];
}

export interface CodexSessionVisibilityRepairRequestOptions {
  mode?: CodexSessionVisibilityRepairMode;
  dryRun?: boolean;
  targetProvider?: string | null;
  targetInstanceId?: string | null;
  repairInstanceIds?: string[] | null;
  sessionIds?: string[] | null;
}

export interface CodexSessionVisibilityRepairProgress {
  runId?: string | null;
  mode: CodexSessionVisibilityRepairMode;
  stage: string;
  percent: number;
  current: number;
  total: number;
  instanceId?: string | null;
  instanceName?: string | null;
}

export interface CodexSessionVisibilityRepairSummary {
  historyRepairWarning?: string | null;
  instanceCount: number;
  mutatedInstanceCount: number;
  changedRolloutFileCount: number;
  updatedSqliteRowCount: number;
  updatedSqliteTimestampRowCount: number;
  addedSessionIndexEntryCount: number;
  updatedSessionIndexEntryCount: number;
  insertedCatalogRowCount: number;
  removedCatalogRowCount: number;
  updatedGlobalStateEntryCount: number;
  skippedRolloutFileCount: number;
  encryptedContentWarning?: string | null;
  skippedSqliteFileCount: number;
  metadataRebuildFailedCount: number;
  historyProjectionCount?: number;
  localProjectRecoveryDeferred?: boolean;
  localProjectRecoveryDeferredMessage?: string;
  localProjectRecovery?: {
    projects: number;
    assignments: number;
    threadRows: number;
    catalogRows: number;
    skippedProjects: number;
    ambiguousThreads: number;
  };
  items: CodexSessionVisibilityRepairItem[];
  backupDirs: string[];
  message: string;
}

export interface CodexSessionLocation {
  instanceId: string;
  instanceName: string;
  running: boolean;
}

export interface CodexSessionRecord {
  sessionId: string;
  /** conversation | external | subagent */
  sessionKind?: string;
  title: string;
  cwd: string;
  /** 官方客户端项目名（可重命名），用于分组标题，缺失时回退到目录名。 */
  projectName?: string | null;
  updatedAt?: number | null;
  locationCount: number;
  locations: CodexSessionLocation[];
}

export interface CodexSessionSearchOptions {
  titleQuery?: string | null;
  contentQuery?: string | null;
}

export interface CodexSessionTokenStats {
  sessionId: string;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
}

export interface CodexSessionUsageTotals {
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  totalTokens: number;
  requestCount: number;
  estimatedCostUsd?: number;
}

export interface CodexSessionUsageBreakdownRow {
  estimatedCostUsd?: number | null;
  key: string;
  label: string;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  totalTokens: number;
  requestCount: number;
}

export interface CodexSessionUsageInstanceOption {
  id: string;
  name: string;
}

export interface CodexSessionUsageQuery {
  fromTimestamp?: number | null;
  toTimestamp?: number | null;
  instanceId?: string | null;
  model?: string;
  projectKey?: string;
  sessionId?: string;
  includeProjects?: boolean;
}

export interface CodexSessionUsageCursor {
  timestamp: number;
  requestId: string;
}

export interface CodexSessionUsageRequest extends CodexSessionUsageCursor {
  instanceId: string;
  instanceName: string;
  sessionId: string;
  sessionTitle: string;
  projectPath: string;
  model: string;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  estimatedCostUsd: number | null;
  firstResponseMs?: number | null;
  outputGenerationMs?: number | null;
  tokensPerSecond?: number | null;
}

export interface CodexSessionUsagePage {
  rows: CodexSessionUsageRequest[];
  nextCursor: CodexSessionUsageCursor | null;
}

export interface CodexSessionUsageReport {
  totals: CodexSessionUsageTotals;
  byModel: CodexSessionUsageBreakdownRow[];
  byInstance: CodexSessionUsageBreakdownRow[];
  byProject: CodexSessionUsageBreakdownRow[];
  projectsPending: boolean;
  modelOptions: CodexSessionUsageInstanceOption[];
  projectOptions: CodexSessionUsageInstanceOption[];
  byDay: CodexSessionUsageBreakdownRow[];
  byHour?: CodexSessionUsageBreakdownRow[];
  instances: CodexSessionUsageInstanceOption[];
  fromTimestamp?: number | null;
  toTimestamp?: number | null;
  lastSyncedAt?: number | null;
  filesTracked: number;
  eventCount: number;
  deferredFiles: number;
  lastErrorCount: number;
}

export interface CodexSessionUsageSyncResult {
  imported: number;
  skipped: number;
  filesScanned: number;
  filesChanged: number;
  deferredFiles: number;
  errors: string[];
  rebuilt: boolean;
  report?: CodexSessionUsageReport | null;
}

export interface CodexInstanceTargetThreadSyncSummary {
  requestedSessionCount: number;
  targetInstanceId: string;
  targetInstanceName: string;
  syncedSessionCount: number;
  skippedExistingCount: number;
  missingSessionCount: number;
  backupDir?: string | null;
  running: boolean;
  message: string;
}

export interface CodexSessionTrashSummary {
  requestedSessionCount: number;
  trashedSessionCount: number;
  trashedInstanceCount: number;
  /** 运行中、删除后可能需要在客户端刷新才可见的实例数。 */
  runningInstanceCount?: number;
  /** 官方删除未完成、已回退到文件方式删除的实例数。 */
  officialDeleteFallbackInstanceCount?: number;
  /** 官方侧边栏索引重建失败的实例数。 */
  metadataRebuildFailedInstanceCount?: number;
  trashDirs: string[];
  message: string;
}

export interface CodexTrashedSessionLocation {
  instanceId: string;
  instanceName: string;
}

export interface CodexTrashedSessionRecord {
  sessionId: string;
  title: string;
  cwd: string;
  deletedAt?: number | null;
  sizeBytes: number;
  locationCount: number;
  locations: CodexTrashedSessionLocation[];
}

export interface CodexSessionRestoreSummary {
  requestedSessionCount: number;
  restoredSessionCount: number;
  restoredInstanceCount: number;
  message: string;
}

export interface CodexSessionTrashDeleteSummary {
  requestedSessionCount: number;
  deletedSessionCount: number;
  deletedEntryCount: number;
  freedSizeBytes: number;
  message: string;
}

export interface CodexSessionExportSummary {
  requestedSessionCount: number;
  exportedSessionCount: number;
  skippedSessionCount: number;
  exportPath: string;
  message: string;
}

export interface CodexSessionExportPreviewItem {
  sessionId: string;
  title: string;
  cwd: string;
  updatedAt?: number | null;
  sizeBytes: number;
  sourceInstanceId: string;
  sourceInstanceName: string;
}

export interface CodexSessionExportPreview {
  requestedSessionCount: number;
  exportableSessionCount: number;
  missingSessionCount: number;
  totalSizeBytes: number;
  items: CodexSessionExportPreviewItem[];
  unavailable?: Array<{ sessionId: string; title: string; reason: string }>;
}

export type CodexSessionImportPreviewStatus =
  | 'ready'
  | 'duplicate'
  | 'conflict'
  | 'invalid';

export interface CodexSessionImportPreviewItem {
  sessionId: string;
  title: string;
  cwd: string;
  updatedAt?: number | null;
  sizeBytes: number;
  status: CodexSessionImportPreviewStatus;
  reason?: string | null;
  existingInstanceNames: string[];
}

export interface CodexSessionImportPreview {
  packageVersion: number;
  exportedAt?: string | null;
  importFilePath: string;
  targetInstanceId: string;
  targetInstanceName: string;
  totalSessionCount: number;
  importableSessionCount: number;
  items: CodexSessionImportPreviewItem[];
}

export interface CodexSessionImportSummary {
  requestedSessionCount: number;
  importedSessionCount: number;
  skippedSessionCount: number;
  targetInstanceId: string;
  targetInstanceName: string;
  message: string;
}

export type CodexSessionTransferOperation = 'export' | 'import';

export interface CodexSessionTransferProgress {
  transferId: string;
  operation: CodexSessionTransferOperation;
  phase: string;
  current: number;
  total: number;
  percent: number;
  currentLabel?: string | null;
  running: boolean;
}

type JsonRecord = Record<string, unknown>;

function toJsonRecord(value: unknown): JsonRecord | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as JsonRecord)
    : null;
}

function toStringValue(value: unknown): string | undefined {
  if (typeof value === "string") {
    const trimmed = value.trim();
    return trimmed || undefined;
  }
  if (typeof value === "number" || typeof value === "boolean") {
    return String(value);
  }
  return undefined;
}

function toBoolValue(value: unknown): boolean | undefined {
  if (typeof value === "boolean") return value;
  if (typeof value === "number") {
    if (value === 1) return true;
    if (value === 0) return false;
  }
  if (typeof value === "string") {
    const normalized = value.trim().toLowerCase();
    if (normalized === "true") return true;
    if (normalized === "false") return false;
  }
  return undefined;
}

function toFiniteNumber(value: unknown): number | undefined {
  if (typeof value === "number") {
    return Number.isFinite(value) ? value : undefined;
  }
  if (typeof value === "string" && value.trim()) {
    const parsed = Number(value.trim());
    return Number.isFinite(parsed) ? parsed : undefined;
  }
  return undefined;
}

function decodeJwtPayload(token: string | undefined): JsonRecord | null {
  if (!token) return null;
  const parts = token.split(".");
  if (parts.length < 2) return null;

  const payloadPart = parts[1];
  const padded = payloadPart + "=".repeat((4 - (payloadPart.length % 4)) % 4);
  const base64 = padded.replace(/-/g, "+").replace(/_/g, "/");

  try {
    const binary = atob(base64);
    const bytes = Uint8Array.from(binary, (char) => char.charCodeAt(0));
    const text = new TextDecoder().decode(bytes);
    return toJsonRecord(JSON.parse(text));
  } catch {
    return null;
  }
}

function normalizeWorkspaceList(value: unknown): CodexWorkspace[] {
  if (!Array.isArray(value)) return [];
  const dedupe = new Set<string>();
  const result: CodexWorkspace[] = [];

  value.forEach((item) => {
    const record = toJsonRecord(item);
    if (!record) return;
    const id =
      toStringValue(record.id) ||
      toStringValue(record.organization_id) ||
      toStringValue(record.workspace_id);
    const title =
      toStringValue(record.title) ||
      toStringValue(record.name) ||
      toStringValue(record.display_name) ||
      toStringValue(record.workspace_name) ||
      toStringValue(record.organization_name);
    if (!id && !title) return;
    const dedupeKey = `${id || ""}::${title || ""}`;
    if (dedupe.has(dedupeKey)) return;
    dedupe.add(dedupeKey);
    result.push({
      id: id || "",
      title: title || id || "",
      role: toStringValue(record.role),
      is_default: toBoolValue(record.is_default),
    });
  });

  return result;
}

export function getCodexAuthMetadata(account: CodexAccount): CodexAuthMetadata {
  const idTokenPayload = decodeJwtPayload(account.tokens?.id_token);
  const accessTokenPayload = decodeJwtPayload(account.tokens?.access_token);
  const idTokenAuthData = toJsonRecord(
    idTokenPayload?.["https://api.openai.com/auth"],
  );
  const accessTokenAuthData = toJsonRecord(
    accessTokenPayload?.["https://api.openai.com/auth"],
  );

  const chatgptAccountId =
    account.account_id ||
    toStringValue(idTokenAuthData?.chatgpt_account_id) ||
    toStringValue(accessTokenAuthData?.chatgpt_account_id) ||
    toStringValue(idTokenAuthData?.account_id);
  const authProvider = toStringValue(idTokenPayload?.auth_provider);
  const userId =
    account.user_id ||
    toStringValue(idTokenAuthData?.chatgpt_user_id) ||
    toStringValue(accessTokenAuthData?.chatgpt_user_id) ||
    toStringValue(idTokenAuthData?.user_id) ||
    toStringValue(accessTokenAuthData?.user_id) ||
    toStringValue(idTokenPayload?.sub);
  const workspaces = normalizeWorkspaceList(idTokenAuthData?.organizations);

  return {
    chatgptAccountId,
    authProvider,
    userId,
    workspaces,
  };
}

export function formatCodexLoginProvider(
  rawProvider: string | undefined,
): string {
  const value = rawProvider?.trim();
  if (!value) return "";
  const normalized = value.toLowerCase();
  if (normalized === "google") return "Google";
  if (normalized === "github") return "GitHub";
  if (normalized === "microsoft") return "Microsoft";
  if (normalized === "apple") return "Apple";
  if (normalized === "password") return "Password";
  return value;
}

function normalizeCodeReviewWindow(
  window: JsonRecord,
  fallback: "hourly" | "weekly",
): CodexCodeReviewQuotaMetric | null {
  const usedPercent = toFiniteNumber(window.used_percent);
  if (usedPercent === undefined) return null;
  const percentage = Math.max(0, Math.min(100, 100 - Math.round(usedPercent)));
  const limitWindowSeconds = toFiniteNumber(window.limit_window_seconds);
  const windowMinutes =
    limitWindowSeconds !== undefined && limitWindowSeconds > 0
      ? Math.ceil(limitWindowSeconds / 60)
      : undefined;
  const resetAt = toFiniteNumber(window.reset_at);
  const resetAfterSeconds = toFiniteNumber(window.reset_after_seconds);
  const resetTime =
    resetAt ??
    (resetAfterSeconds !== undefined && resetAfterSeconds >= 0
      ? Math.floor(Date.now() / 1000) + resetAfterSeconds
      : undefined);

  return {
    percentage,
    label: getCodexQuotaWindowLabel(windowMinutes, fallback),
    resetTime,
  };
}

export function getCodexSkydiveUsage(account?: CodexAccount | null) {
  if (!account || isCodexApiKeyAccount(account) || isCodexAgentIdentityAccount(account)
    || isCodexWebSessionAccount(account) || isCodexPendingOAuthAccount(account)) return null;

  const raw = toJsonRecord(account.quota?.raw_data);
  const skydive = toJsonRecord(raw?.cockpit_skydive);
  const usage = toJsonRecord(skydive?.usage);
  const percent = usage?.remaining_percent;
  if (typeof percent !== "number" || !Number.isFinite(percent) || percent < 0 || percent > 100) {
    return null;
  }
  const reset = usage?.reset_at;
  return {
    percent,
    trial: usage?.is_trial === true,
    resetAt: usage?.will_reset !== false && typeof reset === "number" && reset > 0
      && Number.isFinite(new Date(reset * 1000).getTime()) ? reset : undefined,
    checkedAt: typeof skydive?.checked_at === "number" ? skydive.checked_at : undefined,
  };
}

export function getCodexCodeReviewQuotaMetric(
  quota: CodexQuota | undefined,
): CodexCodeReviewQuotaMetric | null {
  const raw = toJsonRecord(quota?.raw_data);
  const rateLimit = toJsonRecord(raw?.code_review_rate_limit);
  if (!rateLimit) return null;

  const primaryWindow = toJsonRecord(rateLimit.primary_window);
  const secondaryWindow = toJsonRecord(rateLimit.secondary_window);

  return (
    (primaryWindow
      ? normalizeCodeReviewWindow(primaryWindow, "hourly")
      : null) ||
    (secondaryWindow
      ? normalizeCodeReviewWindow(secondaryWindow, "weekly")
      : null)
  );
}

export function getCodexMonthlyCreditUsage(
  quota: CodexQuota | undefined,
): CodexMonthlyCreditUsage | null {
  const raw = toJsonRecord(quota?.raw_data);
  if (!raw) return null;

  const spendControl = toJsonRecord(raw.spend_control);
  const individualLimit = toJsonRecord(spendControl?.individual_limit);
  if (individualLimit) {
    const total = toFiniteNumber(individualLimit.limit);
    const used = toFiniteNumber(individualLimit.used);
    const remaining =
      toFiniteNumber(individualLimit.remaining) ??
      (total != null && used != null ? Math.max(0, total - used) : undefined);
    const remainingPercent =
      toFiniteNumber(individualLimit.remaining_percent) ??
      (total != null && total > 0 && remaining != null
        ? Math.round((remaining / total) * 100)
        : undefined);

    if (
      total != null ||
      used != null ||
      remaining != null ||
      remainingPercent != null
    ) {
      const resetAfterSeconds = toFiniteNumber(
        individualLimit.reset_after_seconds,
      );
      return {
        used,
        total,
        remaining,
        remainingPercent:
          remainingPercent == null
            ? undefined
            : Math.max(0, Math.min(100, Math.round(remainingPercent))),
        resetTime:
          normalizeCodexUnixSeconds(individualLimit.reset_at) ??
          (resetAfterSeconds != null && resetAfterSeconds >= 0
            ? Math.floor(Date.now() / 1000) + resetAfterSeconds
            : undefined),
      };
    }
  }

  // Older responses may expose only a credits balance without the effective limit.
  const credits = toJsonRecord(raw.credits);
  if (!credits) return null;
  const unlimited = toBoolValue(credits.unlimited) ?? false;
  const balance = toStringValue(credits.balance);
  const remaining =
    toFiniteNumber(credits.remaining) ?? toFiniteNumber(credits.balance);
  if (!unlimited && balance == null && remaining == null) return null;
  return { balance, remaining, unlimited };
}

function normalizeCodexAdditionalLimitLabel(
  limitName: string,
  meteredFeature: string,
): string {
  const fallback = limitName || meteredFeature;
  if (!fallback) return "";
  return fallback
    .replace(/^gpt[-\s]*/i, "GPT ")
    .replace(/[-_]+/g, " ")
    .replace(/\s+/g, " ")
    .replace(/\bcodex\b/gi, "Codex")
    .replace(/\bspark\b/gi, "Spark")
    .trim();
}

function normalizeCodexUnixSeconds(value: unknown): number | undefined {
  const timestamp = toFiniteNumber(value);
  if (timestamp === undefined || timestamp <= 0) return undefined;
  return Math.floor(timestamp > 10_000_000_000 ? timestamp / 1000 : timestamp);
}

function normalizeAdditionalRateLimitWindow(
  window: JsonRecord,
  fallback: "hourly" | "weekly",
): Pick<CodexQuotaWindow, "label" | "percentage" | "resetTime" | "windowMinutes"> | null {
  const usedPercent = toFiniteNumber(window.used_percent);
  if (usedPercent === undefined) return null;
  const percentage = Math.max(0, Math.min(100, 100 - Math.round(usedPercent)));
  const limitWindowSeconds = toFiniteNumber(window.limit_window_seconds);
  const windowMinutes =
    limitWindowSeconds !== undefined && limitWindowSeconds > 0
      ? Math.ceil(limitWindowSeconds / 60)
      : undefined;

  return {
    label: getCodexQuotaWindowLabel(windowMinutes, fallback),
    percentage,
    resetTime: normalizeCodexUnixSeconds(window.reset_at),
    windowMinutes,
  };
}

export function getCodexAdditionalQuotaWindows(
  quota: CodexQuota | undefined,
): CodexAdditionalQuotaWindow[] {
  const raw = toJsonRecord(quota?.raw_data);
  const additionalRateLimits = raw?.additional_rate_limits;
  if (!Array.isArray(additionalRateLimits)) return [];

  return additionalRateLimits.flatMap((entry, sourceIndex) => {
    const record = toJsonRecord(entry);
    const rateLimit = toJsonRecord(record?.rate_limit);
    if (!record || !rateLimit) return [];

    const limitName = toStringValue(record.limit_name) || "";
    const meteredFeature = toStringValue(record.metered_feature) || "";
    const limitLabel = normalizeCodexAdditionalLimitLabel(
      limitName,
      meteredFeature,
    );
    // Spark and other model-specific windows stay in this list so the UI switch
    // (`showAdditionalQuota` / additional:* keys) remains the sole hide control.
    const allowed = toBoolValue(rateLimit.allowed);
    const limitReached = toBoolValue(rateLimit.limit_reached);
    const result: CodexAdditionalQuotaWindow[] = [];

    ([
      ["primary_window", "primary", "hourly"] as const,
      ["secondary_window", "secondary", "weekly"] as const,
    ]).forEach(([windowKey, windowKind, fallback]) => {
      const window = toJsonRecord(rateLimit[windowKey]);
      if (!window) return;
      const normalized = normalizeAdditionalRateLimitWindow(window, fallback);
      if (!normalized) return;
      result.push({
        id: `additional:${sourceIndex}:${windowKind}`,
        sourceIndex,
        windowKind,
        limitName,
        limitLabel,
        meteredFeature,
        allowed,
        limitReached,
        ...normalized,
      });
    });

    return result;
  });
}

export function isCodexApiKeyAccount(account: CodexAccount): boolean {
  return (account.auth_mode || "").trim().toLowerCase() === "apikey";
}

// Fixed account-type name requested by the product, like the existing API label.
// This presentation category never changes the stored subscription or permissions.
export const CODEX_OFFICIAL_API_LABEL = "官API";

export function isCodexOfficialApiAccount(account: CodexAccount): boolean {
  return isCodexApiKeyAccount(account) && isOpenAIOfficialUsageAccount(account);
}

/** A service reference to separate ChatGPT plan credentials, never a Codex login. */
export function isCodexChatgptPlanAccount(account: CodexAccount): boolean {
  return account.api_provider_id === "cockpit_chatgpt_plan";
}

export function isCodexPendingOAuthAccount(account?: CodexAccount | null): boolean {
  if (!account) return false;
  if ((account.authorization_status || "").trim().toLowerCase() === "pending") {
    return true;
  }
  if (isCodexApiKeyAccount(account)) return false;
  if (isCodexAgentIdentityAccount(account)) return false;
  if (isCodexAccountDisplayCache(account)) return false;
  const hasToken =
    Boolean((account.tokens?.access_token || "").trim()) ||
    Boolean((account.tokens?.refresh_token || "").trim()) ||
    Boolean((account.tokens?.id_token || "").trim());
  const hasSavedNote =
    Boolean((account.account_note || "").trim()) ||
    Boolean((account.two_factor_secret || "").trim()) ||
    Boolean((account.account_password || "").trim()) ||
    Boolean((account.phone_number || "").trim()) ||
    Boolean((account.mail_url || "").trim());
  return !hasToken && hasSavedNote;
}

export const CODEX_ACCOUNT_DISPLAY_CACHE = Symbol('Codex account display cache');

export function isCodexAccountDisplayCache(account: CodexAccount): boolean {
  return CODEX_ACCOUNT_DISPLAY_CACHE in account;
}

export function isCodexNewApiAccount(account: CodexAccount): boolean {
  const providerId = (account.api_provider_id || "").trim().toLowerCase();
  const planType = (account.plan_type || "").trim().toUpperCase();
  return (
    isCodexApiKeyAccount(account) &&
    (providerId === "cockpit_api" ||
      providerId === "new_api" ||
      isCodexCockpitApiBaseUrl(account.api_base_url) ||
      planType === "COCKPIT API" ||
      planType === "NEW_API_EXCLUSIVE")
  );
}

/** Historical name: covers API-key protocols that require the local bridge. */
export function isCodexChatCompletionsApiKeyAccount(
  account: CodexAccount,
): boolean {
  return (
    isCodexApiKeyAccount(account) &&
    ["chat_completions", "anthropic"].includes((account.api_wire_api || "").trim().toLowerCase())
  );
}

/** 获取订阅类型显示名称 */
export function getCodexPlanDisplayName(planType?: string): string {
  if (!planType) return "FREE";
  const upper = planType.toUpperCase();
  if (upper.includes("TEAM")) return "TEAM";
  if (upper.includes("ENTERPRISE")) return "ENTERPRISE";
  if (upper.includes("PLUS")) return "PLUS";
  if (upper.includes("PRO")) return "PRO";
  if (upper.includes("API")) return "API";
  return upper;
}

function normalizeCodexPlanKey(planType?: string): string {
  const normalized = (planType || "").trim().toLowerCase();
  if (!normalized) return "free";
  if (normalized.includes("api")) return "api_key";
  if (normalized.includes("enterprise")) return "enterprise";
  if (normalized.includes("business")) return "business";
  if (normalized.includes("team")) return "team";
  if (normalized.includes("edu")) return "edu";
  if (normalized.includes("go")) return "go";
  if (normalized.includes("plus")) return "plus";
  if (normalized.includes("pro")) return "pro";
  if (normalized.includes("free")) return "free";
  return normalized;
}

function getCodexEffectivePlanKey(account: CodexAccount): string {
  if (isCodexChatgptPlanAccount(account)) return "chatgpt_plan";
  const planKey = normalizeCodexPlanKey(account.plan_type);
  if (
    planKey === "free" ||
    isCodexApiKeyAccount(account) ||
    isCodexPendingOAuthAccount(account) ||
    isCodexAgentIdentityAccount(account) ||
    isCodexWebSessionAccount(account)
  ) {
    return planKey;
  }

  const subscriptionExpiry = parseCodexSubscriptionDate(
    account.subscription_active_until,
  );
  if (subscriptionExpiry && subscriptionExpiry.getTime() <= Date.now()) {
    return "free";
  }
  return planKey;
}

export function isCodexExplicitFreePlanType(planType?: string): boolean {
  const normalized = (planType || "").trim();
  if (!normalized) return false;
  return normalizeCodexPlanKey(planType) === "free";
}

export function isCodexEffectiveFreePlan(account: CodexAccount): boolean {
  return getCodexEffectivePlanKey(account) === "free";
}

function normalizeCodexProTier(value?: string): 100 | 200 | 500 | undefined {
  const normalized = (value || "")
    .trim()
    .toLowerCase()
    .replace(/[_\s]+/g, "-");
  if (
    normalized === "prolite" ||
    normalized === "pro-lite" ||
    normalized === "pro-5x" ||
    normalized === "codex-pro-5x" ||
    normalized === "pro-100" ||
    normalized === "chatgptprolite"
  ) {
    return 100;
  }
  if (
    normalized === "pro" ||
    normalized === "pro-20x" ||
    normalized === "codex-pro-20x" ||
    normalized === "pro-200" ||
    normalized === "chatgptpro"
  ) {
    return 200;
  }
  if (
    normalized === "promax" ||
    normalized === "pro-max" ||
    normalized === "pro-500" ||
    normalized === "chatgptpromax"
  ) {
    return 500;
  }
  return undefined;
}

type CodexPlanSource = Pick<CodexAccount, 'plan_type' | 'auth_file_plan_type' | 'quota'>;

function getCodexProTier(account: CodexPlanSource): 100 | 200 | 500 {
  const planTier = normalizeCodexProTier(account.plan_type);
  if (planTier === 100 || planTier === 500) return planTier;

  // Usage is an official response; it takes precedence over legacy filename hints.
  const usagePlan = toStringValue(toJsonRecord(account.quota?.raw_data)?.plan_type);
  const usageTier = normalizeCodexProTier(usagePlan);
  if (usageTier) return usageTier;

  // Older imports stored a generic `pro` and a filename hint. In that context
  // `promax` meant 20x (200), whereas the official plan_type `promax` means 500.
  const legacyTier = normalizeCodexProTier(account.auth_file_plan_type);
  return legacyTier === 100 ? 100 : 200;
}

export function getCodexSubscriptionBadge(
  source: CodexPlanSource,
  key = normalizeCodexPlanKey(source.plan_type),
): CodexPlanBadgePresentation {
  const label = getCodexPlanDisplayName(key);
  if (key !== "pro") return { label, className: key === "plus" ? "plus codex-plus" : key };
  const tier = getCodexProTier(source);
  const variant = tier === 100 ? "lite" : tier === 500 ? "500" : "max";
  return { label: `${label} ${tier}`, className: `pro codex-pro-${variant}` };
}

export interface CodexPlanBadgePresentation {
  label: string;
  className: string;
}

function hasAntigravityPlan(account: CodexAccount): boolean {
  return account.api_credential_kind === 'antigravity_acp' || account.api_credential_kind === 'antigravity_oauth';
}

// ID-only snapshots use the format generated by AcpLaunchPlatform::account_id.
export function codexSnapshotPlanPlatform(id?: string) {
  const match = id?.match(/^codex_(antigravity|workbuddy)_[a-f0-9]{32}$/);
  return match?.[1] === 'antigravity' ? 'antigravity' : match ? 'workbuddy' : 'codex';
}

export function getCodexPlanBadgePresentation(
  account: CodexAccount,
  options?: { preserveRawNonProLabel?: boolean },
): CodexPlanBadgePresentation {
  const official = isCodexChatgptPlanAccount(account);
  const workbuddy = account.api_credential_kind === 'workbuddy_acp';
  if (account.service_source_plan_badge && (official || workbuddy || hasAntigravityPlan(account) || account.upstream_grok_account_id)) {
    return { ...account.service_source_plan_badge };
  }
  if (hasAntigravityPlan(account)) {
    const { label, className } = getAntigravityTierBadge({ subscription_tier: account.plan_type });
    return { label, className };
  }
  if (workbuddy) return getCodebuddySuiteSnapshotPlanBadge('workbuddy', account.plan_type);
  if (isCodexOfficialApiAccount(account)) return { label: CODEX_OFFICIAL_API_LABEL, className: "api-key codex-official-api" };

  const raw = account.plan_type?.trim();
  const key = official ? normalizeCodexPlanKey(raw) : getCodexEffectivePlanKey(account);
  const badge = getCodexSubscriptionBadge(account, key);
  if (official) {
    badge.label = raw || "ChatGPT";
    if (!raw) badge.className = "api-key chatgpt-plan";
  } else if (isCodexNewApiAccount(account)) {
    badge.label = raw || "Cockpit Api";
    badge.className = "api-key new-api-exclusive";
  } else if (isCodexApiKeyAccount(account)) {
    badge.label = "API";
  }
  if (options?.preserveRawNonProLabel && key !== 'pro') {
    badge.label = raw || account.auth_file_plan_type?.trim() || badge.label;
  }
  return badge;
}

export function getCodexPlanBadgePresentationWithStyle(
  account: CodexAccount,
  styleClassName?: string,
): CodexPlanBadgePresentation {
  const base = getCodexPlanBadgePresentation(account);
  if (!styleClassName) {
    return base;
  }
  return {
    label: base.label,
    className: `${base.className} ${styleClassName}`.trim(),
  };
}

export function getCodexPlanFilterKey(account: CodexAccount): string {
  if (isCodexChatgptPlanAccount(account)) return "CHATGPT_PLAN";
  if (isCodexPendingOAuthAccount(account)) return "PENDING";
  if (hasAntigravityPlan(account) || account.api_credential_kind === 'workbuddy_acp') {
    return getCodexPlanBadgePresentation(account).label.toUpperCase();
  }
  if (isCodexOfficialApiAccount(account)) return CODEX_OFFICIAL_API_LABEL;
  return getCodexEffectivePlanKey(account).toUpperCase();
}

export function isCodexTeamLikePlan(planType?: string): boolean {
  if (!planType) return false;
  const upper = planType.toUpperCase();
  return (
    upper.includes("TEAM") ||
    upper.includes("BUSINESS") ||
    upper.includes("ENTERPRISE") ||
    upper.includes("EDU")
  );
}

export function hasCodexAccountName(account: CodexAccount): boolean {
  return (
    typeof account.account_name === "string" &&
    account.account_name.trim().length > 0
  );
}

export function hasCodexAccountStructure(account: CodexAccount): boolean {
  return (
    typeof account.account_structure === "string" &&
    account.account_structure.trim().length > 0
  );
}

/** 获取配额百分比的样式类名 */
export function getCodexQuotaClass(percentage: number): string {
  if (percentage >= 80) return "high";
  if (percentage >= 40) return "medium";
  if (percentage >= 10) return "low";
  return "critical";
}

type Translate = (key: string, options?: Record<string, unknown>) => string;

const DAY_IN_MS = 24 * 60 * 60 * 1000;
const HOUR_IN_MS = 60 * 60 * 1000;

export type CodexSubscriptionExpiryBucket =
  | "missing"
  | "access_token_only"
  | "expired"
  | "within_24h"
  | "within_7d"
  | "within_30d"
  | "active";

export interface CodexSubscriptionPresentation {
  bucket: CodexSubscriptionExpiryBucket;
  tone: "missing" | "expired" | "warning" | "active";
  valueText: string;
  detailText: string;
  titleText: string;
  timestampMs: number | null;
}

export function parseCodexSubscriptionDate(value?: string): Date | null {
  const trimmed = (value || "").trim();
  if (!trimmed) return null;

  if (/^\d+$/.test(trimmed)) {
    let timestamp = Number(trimmed);
    if (!Number.isFinite(timestamp)) return null;
    if (timestamp < 1_000_000_000_000) {
      timestamp *= 1000;
    }
    const date = new Date(timestamp);
    return Number.isNaN(date.getTime()) ? null : date;
  }

  const parsed = new Date(trimmed);
  return Number.isNaN(parsed.getTime()) ? null : parsed;
}

function formatCodexSubscriptionDate(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function getCodexSubscriptionExpiryBucket(
  subscriptionActiveUntil?: string,
): CodexSubscriptionExpiryBucket {
  const date = parseCodexSubscriptionDate(subscriptionActiveUntil);
  if (!date) return "missing";

  const diffMs = date.getTime() - Date.now();
  if (diffMs <= 0) return "expired";
  if (diffMs <= HOUR_IN_MS * 24) return "within_24h";
  if (diffMs <= DAY_IN_MS * 7) return "within_7d";
  if (diffMs <= DAY_IN_MS * 30) return "within_30d";
  return "active";
}

export function getCodexSubscriptionPresentation(
  subscriptionActiveUntil: string | undefined,
  t: Translate,
): CodexSubscriptionPresentation {
  const date = parseCodexSubscriptionDate(subscriptionActiveUntil);
  if (!date) {
    const valueText = t("codex.subscription.unknown");
    const detailText = t("codex.subscription.missingDetail");
    return {
      bucket: "missing",
      tone: "missing",
      valueText,
      detailText,
      titleText: t("codex.subscription.titleUnknown"),
      timestampMs: null,
    };
  }

  const timestampMs = date.getTime();
  const diffMs = timestampMs - Date.now();
  const detailText = formatCodexSubscriptionDate(date);

  if (diffMs <= 0) {
    const valueText = t("codex.subscription.expired");
    return {
      bucket: "expired",
      tone: "expired",
      valueText,
      detailText,
      titleText: t("codex.subscription.titleWithDate", { date: detailText }),
      timestampMs,
    };
  }

  if (diffMs < DAY_IN_MS) {
    const hours = Math.max(1, Math.ceil(diffMs / HOUR_IN_MS));
    const valueText = t("codex.subscription.hoursLeft", { count: hours });
    return {
      bucket: "within_24h",
      tone: "warning",
      valueText,
      detailText,
      titleText: t("codex.subscription.titleWithDate", { date: detailText }),
      timestampMs,
    };
  }

  const days = Math.ceil(diffMs / DAY_IN_MS);
  const valueText =
    days > 99
      ? t("codex.subscription.over99Days")
      : t("codex.subscription.daysLeft", { count: days });

  return {
    bucket: getCodexSubscriptionExpiryBucket(subscriptionActiveUntil),
    tone: days <= 7 ? "warning" : "active",
    valueText,
    detailText,
    titleText: t("codex.subscription.titleWithDate", { date: detailText }),
    timestampMs,
  };
}

export function isCodexOpaqueAccessTokenOnlyAccount(
  account: CodexAccount,
): boolean {
  const accessToken = account.tokens?.access_token?.trim() || "";
  const refreshToken = account.tokens?.refresh_token?.trim() || "";
  return accessToken.startsWith("at-") && !refreshToken;
}

function isCodexAccessTokenOnlySubscriptionLimited(account: CodexAccount): boolean {
  if (!isCodexTeamLikePlan(account.plan_type)) return false;
  if (!isCodexOpaqueAccessTokenOnlyAccount(account)) return false;
  if (!account.quota || account.quota_error) return false;
  const lastError = account.subscription_query_last_error || "";
  return /no_matching_rule|rejected_by_access_enforcement|access enforcement/i.test(
    lastError,
  );
}

export function getCodexSubscriptionPresentationForAccount(
  account: CodexAccount,
  t: Translate,
): CodexSubscriptionPresentation {
  const base = getCodexSubscriptionPresentation(account.subscription_active_until, t);
  if (base.bucket !== "missing") {
    if (!account.subscription_query_last_error) return base;
    return {
      ...base,
      tone: "missing",
      valueText: t("codex.subscription.expiryUnconfirmed"),
      titleText: t("codex.subscription.titleWithUnconfirmedDate", { date: base.detailText }),
    };
  }

  if (!isCodexAccessTokenOnlySubscriptionLimited(account)) return base;

  const valueText = t("codex.subscription.accessTokenOnlyUsable", {
    defaultValue: "Token 可用",
  });
  const detailText = t("codex.subscription.accessTokenOnlyUsableDetail", {
    defaultValue: "订阅信息接口受限，但配额与 Codex 使用正常",
  });
  return {
    bucket: "access_token_only",
    tone: "active",
    valueText,
    detailText,
    titleText: detailText,
    timestampMs: null,
  };
}

export interface CodexQuotaWindow {
  id: "primary" | "secondary";
  label: string;
  percentage: number;
  /** 账号快照中本窗口的剩余比例，未应用前端取整或周额度限制。 */
  remainingPercent: number | null;
  /** 本窗口百分比的观测时刻 (Unix 秒)，未知时为 null。 */
  observedAt: number | null;
  resetTime?: number;
  windowMinutes?: number;
}

export interface CodexEffectiveQuotaPercentages {
  hourly: number | null;
  weekly: number | null;
  weeklyBlocksHourly: boolean;
}

function readCodexQuotaPercentage(value: number): number | null {
  return Number.isFinite(value) && value >= 0 && value <= 100 ? value : null;
}

export function isCodexQuotaWindowPresent(
  quota: CodexQuota,
  window: "hourly" | "weekly",
): boolean {
  const hasPresenceFlags =
    quota.hourly_window_present !== undefined ||
    quota.weekly_window_present !== undefined;
  if (!hasPresenceFlags) {
    // 历史快照没有窗口标记，只使用实际记录的百分比。
    return Object.prototype.hasOwnProperty.call(quota, `${window}_percentage`);
  }
  return window === "hourly"
    ? quota.hourly_window_present === true
    : quota.weekly_window_present === true;
}

export function getCodexEffectiveQuotaPercentages(
  quota: CodexQuota | undefined,
): CodexEffectiveQuotaPercentages {
  if (!quota) {
    return { hourly: null, weekly: null, weeklyBlocksHourly: false };
  }

  const hourly = isCodexQuotaWindowPresent(quota, "hourly")
    ? readCodexQuotaPercentage(quota.hourly_percentage)
    : null;
  const weekly = isCodexQuotaWindowPresent(quota, "weekly")
    ? readCodexQuotaPercentage(quota.weekly_percentage)
    : null;
  const weeklyBlocksHourly = weekly === 0 && hourly != null;

  return {
    hourly: weeklyBlocksHourly ? 0 : hourly,
    weekly,
    weeklyBlocksHourly,
  };
}

export function getCodexQuotaWindowLabel(
  windowMinutes: number | undefined,
  fallback: "hourly" | "weekly" = "hourly",
): string {
  const HOUR_MINUTES = 60;
  const DAY_MINUTES = 24 * HOUR_MINUTES;
  const WEEK_MINUTES = 7 * DAY_MINUTES;
  const safeMinutes =
    typeof windowMinutes === "number" &&
    Number.isFinite(windowMinutes) &&
    windowMinutes > 0
      ? Math.ceil(windowMinutes)
      : null;

  if (safeMinutes == null) {
    return fallback === "weekly" ? "Weekly" : "5h";
  }

  if (safeMinutes >= WEEK_MINUTES - 1) {
    const weeks = Math.ceil(safeMinutes / WEEK_MINUTES);
    return weeks <= 1 ? "Weekly" : `${weeks} Week`;
  }

  if (safeMinutes >= DAY_MINUTES - 1) {
    return `${Math.ceil(safeMinutes / DAY_MINUTES)}d`;
  }

  if (safeMinutes >= HOUR_MINUTES) {
    return `${Math.ceil(safeMinutes / HOUR_MINUTES)}h`;
  }

  return `${Math.ceil(safeMinutes)}m`;
}

export function getCodexQuotaWindows(
  quota: CodexQuota | undefined,
): CodexQuotaWindow[] {
  if (!quota) return [];

  const windows: CodexQuotaWindow[] = [];
  const effective = getCodexEffectiveQuotaPercentages(quota);

  if (isCodexQuotaWindowPresent(quota, "hourly")) {
    windows.push({
      id: "primary",
      label: getCodexQuotaWindowLabel(quota.hourly_window_minutes, "hourly"),
      percentage: Math.round(effective.hourly ?? 0),
      remainingPercent: effective.hourly == null ? null : quota.hourly_percentage,
      observedAt: quota.hourly_observed_at ?? null,
      resetTime: quota.hourly_reset_time,
      windowMinutes: quota.hourly_window_minutes,
    });
  }

  if (isCodexQuotaWindowPresent(quota, "weekly")) {
    windows.push({
      id: "secondary",
      label: getCodexQuotaWindowLabel(quota.weekly_window_minutes, "weekly"),
      percentage: Math.round(effective.weekly ?? 0),
      remainingPercent: effective.weekly,
      observedAt: quota.weekly_observed_at ?? null,
      resetTime: quota.weekly_reset_time,
      windowMinutes: quota.weekly_window_minutes,
    });
  }

  return windows;
}

/** 格式化重置时间显示（相对时间 + 绝对时间） */
export function formatCodexResetTime(
  resetTime: number | undefined,
  t: Translate,
  nowMs: number = Date.now(),
): string {
  if (!resetTime) return "";

  const now = Math.floor(nowMs / 1000);
  const diff = resetTime - now;

  if (diff <= 0) return t("common.shared.quota.resetDone");

  const totalMinutes = Math.floor(diff / 60);
  const days = Math.floor(totalMinutes / (60 * 24));
  const hours = Math.floor((totalMinutes % (60 * 24)) / 60);
  const minutes = totalMinutes % 60;

  let parts = [];
  if (days > 0) parts.push(`${days}d`);
  if (hours > 0) parts.push(`${hours}h`);
  if (minutes > 0) parts.push(`${minutes}m`);

  const relative = parts.length > 0 ? parts.join(" ") : "<1m";
  const absolute = formatCodexResetTimeAbsolute(resetTime);

  return `${relative} (${absolute})`;
}

export function formatCodexResetTimeAbsolute(
  resetTime: number | undefined,
): string {
  if (!resetTime) return "";

  const resetDate = new Date(resetTime * 1000);

  const pad = (value: number) => String(value).padStart(2, "0");
  const month = pad(resetDate.getMonth() + 1);
  const day = pad(resetDate.getDate());
  const hours = pad(resetDate.getHours());
  const minutes = pad(resetDate.getMinutes());

  return `${month}/${day} ${hours}:${minutes}`;
}
