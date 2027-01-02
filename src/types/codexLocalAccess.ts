export type CodexLocalAccessAddressKind = "local" | "lan";
export type CodexLocalAccessScope = "localhost" | "lan";
export type CodexLocalAccessClientBaseUrlHost = "localhost" | "127.0.0.1";
export type CodexLocalAccessImageGenerationMode =
  "enabled" | "images_only" | "disabled";
export type CodexLocalAccessGatewayMode = "legacy" | "sidecar" | "native";
export type CodexApiKeyReasoningCeiling = "none" | "minimal" | import("./codex").CodexReasoningEffort;

export type CodexLocalAccessRequestKind =
  "text" | "image_generation" | "image_edit" | "other";
export type CodexLocalAccessImageGenerationStatus =
  "unknown" | "available" | "unavailable" | "disabled";
export type CodexLocalAccessImageGenerationPolicy =
  | "inherit"
  | "enabled"
  | "disabled";

export const CODEX_CAPABILITY_IDS = [
  'function', 'custom', 'namespace', 'tool_search_client', 'responses_tool_search', 'code_mode_only', 'tool_search', 'web_search',
  'image_generation', 'file_search', 'code_interpreter', 'computer_use', 'mcp',
  'programmatic_tool_calling', 'image_input', 'file_input', 'audio_input', 'video_input', 'compact',
] as const;
export type CodexCapabilityId = typeof CODEX_CAPABILITY_IDS[number];
export type CodexCapabilityDeclaration = 'supported' | 'unsupported';
export interface CodexCapabilityOverride {
  accountId: string;
  /** '*' is an explicit declaration covering every model on this account. */
  model: string;
  capabilities: Partial<Record<CodexCapabilityId, CodexCapabilityDeclaration>>;
}
export interface CodexCapabilityFallbackConfig {
  enabled: boolean;
  accountIds: string[];
  overrides: CodexCapabilityOverride[];
}
export interface CodexMultiAgentConfig {
  optimize: boolean;
  orphanDelegation: boolean;
  compatModels: { accountId: string; model: string }[];
}
export interface CodexCapabilityFallbackTrace {
  reason: 'preflight' | 'upstream_unsupported';
  capabilities: string[];
  fromAccountId: string;
  fromModel: string;
  toAccountId: string;
  toModel: string;
}

export type CodexLocalAccessRoutingStrategy =
  | "auto"
  | "random"
  | "single_account"
  | "quota_high_first"
  | "quota_low_first"
  | "plan_high_first"
  | "plan_low_first"
  | "expiry_soon_first"
  | "five_hour_reset_soon_first"
  | "weekly_reset_soon_first"
  | "custom";

export interface CodexLocalAccessCustomRoutingRule {
  accountId: string;
  priority: number;
  weight: number;
  isBackup: boolean;
  isPreferred: boolean;
}

export interface CodexLocalAccessOAuthQuotaReserve {
  hourlyPercent: number;
  weeklyPercent: number;
  strict?: boolean;
  safetyMarginPercent?: number;
}

export interface CodexLocalAccessAccountModelRule {
  accountId: string;
  excludedModels: string[];
}

export interface CodexLocalAccessModelAlias {
  sourceModel: string;
  alias: string;
  fork: boolean;
}

export interface CodexLocalAccessPriceOverride {
  input?: number | null;
  cachedInput?: number | null;
  output?: number | null;
}

export interface CodexLocalAccessQuotaFloors {
  hourlyPercent: number | null;
  weeklyPercent: number | null;
}

export interface CodexLocalAccessModelPricing {
  modelId: string;
  longContextThresholdTokens?: number | null;
  inputUsdPerMillion: number;
  outputUsdPerMillion: number;
  cachedInputUsdPerMillion?: number | null;
  standardLongInputUsdPerMillion?: number | null;
  standardLongPriceOverride?: boolean;
  standardLongOutputUsdPerMillion?: number | null;
  standardLongCachedInputUsdPerMillion?: number | null;
  priorityInputUsdPerMillion?: number | null;
  priorityOutputUsdPerMillion?: number | null;
  priorityCachedInputUsdPerMillion?: number | null;
  priorityLongInputUsdPerMillion?: number | null;
  priorityLongOutputUsdPerMillion?: number | null;
  priorityLongCachedInputUsdPerMillion?: number | null;
  fastLongOverride?: CodexLocalAccessPriceOverride | null;
  ultrafastLongOverride?: CodexLocalAccessPriceOverride | null;
}

export interface CodexLocalAccessWorkbuddyDelegate {
  providerAccountId: string;
  modelId: string;
  publicModel: string;
  reasoningEffort: string;
}

export type SwitchNoticeMode = "off" | "simple" | "detailed" | "full";

export interface CodexLocalAccessApiKey {
  switchNoticeMode?: SwitchNoticeMode | null;
  /** Explicit fixed-source Native DelegateTool mode; absent means the existing routing path. */
  workbuddyDelegate?: CodexLocalAccessWorkbuddyDelegate | null;
  id: string;
  label: string;
  key: string;
  providerGateway?: unknown | null;
  inheritAccountPool?: boolean;
  accountPoolId?: string;
  accountIds?: string[];
  priorityAccountIds?: string[];
  modelPrefix?: string | null;
  allowedModels: string[];
  excludedModels: string[];
  maxReasoningEffort?: CodexApiKeyReasoningCeiling | null;
  tokenLimit?: number | null;
  tokenUsed: number;
  budget?: import('./codexRemoteService').CodexApiKeyBudget;
  budgetUsage?: import('./codexRemoteService').CodexApiKeyBudgetUsage;
  enabled: boolean;
  createdAt: number;
  updatedAt: number;
  lastUsedAt?: number | null;
}

export interface CodexLocalAccessTimeouts {
  legacyRequestReadTimeoutMs: number;
  legacyUpstreamConnectTimeoutMs: number;
  sidecarStreamOpenTimeoutMs: number;
  sidecarStreamIdleTimeoutMs: number;
  sidecarImageStreamOpenTimeoutMs: number;
  sidecarImageStreamIdleTimeoutMs: number;
  sidecarStreamOpenMaxAttempts: number;
  sidecarStreamKeepaliveSeconds: number;
  websocketConnectTimeoutMs: number;
  websocketConnectBudgetMs: number;
  websocketInitialMessageTimeoutMs: number;
  websocketFragmentTimeoutMs: number;
  websocketIdleTimeoutMs: number;
  websocketHeartbeatIntervalMs: number;
  upstreamSendRetryAttempts: number;
  upstreamSendRetryBaseDelayMs: number;
  upstreamSendRetryMaxDelayMs: number;
  singleAccountStatusRetryAttempts: number;
  singleAccountStatusRetryBaseDelayMs: number;
  singleAccountStatusRetryMaxDelayMs: number;
  sidecarStreamingBootstrapRetries: number;
}

export interface CodexLocalAccessTimeoutPreset {
  id: string;
  name: string;
  timeouts: CodexLocalAccessTimeouts;
  createdAt: number;
  updatedAt: number;
}

export interface CodexLocalAccessAccountPool {
  id: string;
  label: string;
  accountIds: string[];
}

export interface CodexLocalAccessCollection {
  switchNoticeMode?: SwitchNoticeMode;
  antigravityAccountModels?: Record<string, Array<{ id: string }>>;
  workbuddyAccountModels?: Record<string, Array<{ id: string }>>;
  multiAgent?: CodexMultiAgentConfig;
  enabled: boolean;
  port: number;
  apiKey: string;
  apiKeys: CodexLocalAccessApiKey[];
  /** Monotonic native-profile revocation tombstones; never clear in UI snapshots. */
  workbuddyDelegateRevokedKeyIds?: string[];
  accountPools?: CodexLocalAccessAccountPool[];
  accessScope: CodexLocalAccessScope;
  clientBaseUrlHost: CodexLocalAccessClientBaseUrlHost;
  imageGenerationMode: CodexLocalAccessImageGenerationMode;
  imageGenerationModel: string;
  imageGenerationModels?: string[];
  imageGenerationDeletedModels?: string[];
  imageGenerationMainModel?: string | null;
  imageGenerationAccountPolicies: Record<
    string,
    CodexLocalAccessImageGenerationPolicy
  >;
  /** 生图转发账号池：生图与图片编辑请求交给这些 OAuth 或图片 API 来源执行。 */
  imageGenerationAccountIds?: string[];
  imageGenerationAccountModels?: Record<string, string>;
  gatewayMode: CodexLocalAccessGatewayMode;
  nativeGatewayDefaultMigrated?: boolean;
  upstreamProxyUrl?: string | null;
  routingStrategy: CodexLocalAccessRoutingStrategy;
  capabilityFallback?: CodexCapabilityFallbackConfig;
  customRoutingRules: CodexLocalAccessCustomRoutingRule[];
  accountModelRules: CodexLocalAccessAccountModelRule[];
  accountQuotaFloors?: Record<string, CodexLocalAccessQuotaFloors>;
  accountSpeeds?: Record<string, 'standard' | 'fast' | 'ultrafast'>;
  accountConcurrencyLimits?: Record<string, number>;
  modelAliases: CodexLocalAccessModelAlias[];
  compactionModel?: string;
  modelPricingVersion: number;
  modelPricings: CodexLocalAccessModelPricing[];
  debugLogs: boolean;
  /** Request bodies are recorded locally only when explicitly enabled. */
  requestPayloadLogging?: boolean;
  immediateSseResponse: boolean;
  maxConcurrentImageRequests: number;
  maxAccountConcurrency: number;
  accountConcurrencyWaitMs: number;
  excludedModels: string[];
  /** Service-scoped; omitted legacy values default to enabled. */
  sessionIdentityMappingEnabled?: boolean;
  sessionAffinity: boolean;
  sessionAffinityTtlMs: number;
  sessionAffinityDefaultEnabledMigrated?: boolean;
  responsesWebsocketsEnabled: boolean;
  chatClientToolSearch?: boolean;
  chatSkipOldReasoning?: boolean;
  maxRetryCredentials: number;
  maxRetryIntervalMs: number;
  timeouts: CodexLocalAccessTimeouts;
  activeTimeoutPresetId: string;
  timeoutPresets: CodexLocalAccessTimeoutPreset[];
  disableCooling: boolean;
  boundOauthAccountId?: string | null;
  boundOauthQuotaReserve?: CodexLocalAccessOAuthQuotaReserve | null;
  accountIds: string[];
  /** Paused service members retain their scopes and scheduling preferences. */
  pausedAccountIds?: string[];
  /** Display-only ownership; it never grants access to a credential. */
  officialAccountSourceIds?: Record<string, string>;
  /** Active official credential per original service member; never a member ID. */
  officialAccountBindings?: Record<string, string>;
  createdAt: number;
  updatedAt: number;
}

export interface CodexLocalAccessUsageStats {
  requestCount: number;
  successCount: number;
  failureCount: number;
  clientCanceledCount: number;
  upstreamResponseFailedCount: number;
  streamIncompleteCount: number;
  totalLatencyMs: number;
  textRequestCount: number;
  imageRequestCount: number;
  imageGenerationRequestCount: number;
  imageEditRequestCount: number;
  imageGenerationCapabilityFailureCount: number;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  cachedTokens: number;
  reasoningTokens: number;
  estimatedCostUsd: number;
  inputText?: {
    characters: number;
    measuredRequests: number;
  };
}

export interface CodexLocalAccessAccountStats {
  accountId: string;
  email: string;
  usage: CodexLocalAccessUsageStats;
  updatedAt: number;
}

export interface CodexLocalAccessModelStats {
  modelId: string;
  usage: CodexLocalAccessUsageStats;
  updatedAt: number;
}

export interface CodexLocalAccessApiKeyStats {
  apiKeyId: string;
  label: string;
  usage: CodexLocalAccessUsageStats;
  updatedAt: number;
}

export interface CodexLocalAccessStatsWindow {
  since: number;
  updatedAt: number;
  totals: CodexLocalAccessUsageStats;
  accounts: CodexLocalAccessAccountStats[];
  models: CodexLocalAccessModelStats[];
  apiKeys: CodexLocalAccessApiKeyStats[];
  trend: CodexLocalAccessUsageTrendPoint[];
  trendHourly: boolean;
}

export interface CodexLocalAccessUsageTrendPoint {
  bucketStart: number;
  usage: CodexLocalAccessUsageStats;
}

export interface CodexLocalAccessAccountWindowQuery {
  sampleAt?: number | null;
  accountId: string;
  windowKey: string;
  startAt: number;
  endAt: number;
}

export interface CodexLocalAccessAccountWindowStats {
  sampleCostUsd?: number | null;
  accountId: string;
  windowKey: string;
  requestCount: number;
  inputTokens: number;
  cachedTokens: number;
  outputTokens: number;
  totalTokens: number;
  estimatedCostUsd: number;
}

export interface CodexTokenInputBreakdown {
  total_tokens: number;
  uncached_tokens: number;
  cache_read_tokens: number;
  cache_write_tokens: number;
  cache_write_ttl_12h_tokens?: number;
}

export interface CodexTokenOutputBreakdown {
  total_tokens: number;
  non_reasoning_tokens: number;
  reasoning_tokens: number;
}

export interface CodexTokenBreakdown {
  acp?: {
    tool_handoff?: boolean;
    context_used?: number | null;
    context_window?: number | null;
    credits?: number | null;
    cost?: { amount: number; currency: string } | null;
  } | null;
  schema_version: number;
  quality: string;
  total_tokens: number;
  input: CodexTokenInputBreakdown;
  output: CodexTokenOutputBreakdown;
  unclassified_tokens: number;
}

export interface CodexLocalAccessProxyRoute {
  kind: "node" | "proxy" | "direct" | "unknown";
  name: string;
}

export interface CodexLocalAccessUsageEvent {
  connectionSource?: { peerIp: string; kind: 'local' | 'lan' | 'remote' };
  authorizationRoute?: 'official' | 'local_gateway' | null;
  /** Recorded fallback evidence; absent for older logs or pending diagnostics. */
  authorizationFallback?: CodexAuthorizationFallbackTrace | null;
  timestamp: number;
  requestId: string;
  accountId: string;
  email: string;
  /** 请求执行时记录的代理快照；旧日志不按当前账号绑定回填。 */
  proxyRoute?: CodexLocalAccessProxyRoute | null;
  apiKeyId: string;
  apiKeyLabel: string;
  /** 多开实例目录 ID（x-cockpit-instance-id） */
  clientInstanceId?: string;
  modelId: string;
  /** 客户端请求的模型（保留路由命名空间前缀）。 */
  requestedModel?: string;
  /** 实际发送给上游的模型；与请求模型相同时前端只展示一行。 */
  upstreamModel?: string;
  gatewayMode?: CodexLocalAccessGatewayMode | null;
  requestKind: CodexLocalAccessRequestKind;
  serviceTier?: string | null;
  /** Final outbound field (auto when omitted); absent for historical records. */
  requestedServiceTier?: string | null;
  /** Explicit adaptation on the final sent attempt; never inferred from feedback. */
  serviceTierAdaptation?: CodexServiceTierAdaptation | null;
  /** Upstream feedback, preserved verbatim (including default). */
  responseServiceTier?: string | null;
  /** Request reasoning effort (e.g. low/medium/high/xhigh/max), when present. */
  reasoningEffort?: string | null;
  /** Whether the original client request explicitly provided a non-null top_p. */
  clientSentTopP?: boolean;
  /** Passively observed upstream response.top_p, when echoed. */
  observedTopP?: number | null;
  /** Warning-only drift flag when client omitted top_p and observedTopP drifted from 1.0. */
  topPDriftWarning?: boolean;
  success: boolean;
  httpStatus?: number | null;
  errorCategory: string;
  errorMessage: string;
  latencyMs: number;
  /** Time to the first upstream response fragment; absent on older records. */
  firstResponseMs?: number | null;
  /** Observed streaming window for this successful upstream attempt; never inferred for older logs. */
  outputGenerationMs?: number | null;
  /** Unicode scalar count of submitted message and instruction text. */
  inputTextCharacters?: number | null;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  cachedTokens: number;
  reasoningTokens: number;
  tokenBreakdown?: CodexTokenBreakdown | null;
  estimatedCostUsd: number;
  modelPricingVersion: number;
  inputUsdPerMillion: number;
  outputUsdPerMillion: number;
  cachedInputUsdPerMillion?: number | null;
}

export interface CodexLocalAccessStats {
  since: number;
  updatedAt: number;
  totals: CodexLocalAccessUsageStats;
  accounts: CodexLocalAccessAccountStats[];
  models: CodexLocalAccessModelStats[];
  apiKeys: CodexLocalAccessApiKeyStats[];
  daily: CodexLocalAccessStatsWindow;
  weekly: CodexLocalAccessStatsWindow;
  monthly: CodexLocalAccessStatsWindow;
  events: CodexLocalAccessUsageEvent[];
}

export interface CodexLocalAccessUsageEventPage {
  events: CodexLocalAccessUsageEvent[];
  total: number;
  page: number;
  pageSize: number;
  totalPages: number;
}

export interface CodexAuthorizationFallbackTrace {
  reason: string;
  /** Missing on legacy records, which describe an upstream rejection. */
  triggerStage?: string;
  fromAccountId: string;
  toAccountId: string;
  fromRoute: string;
  toRoute: string;
  status?: number | null;
  errorCode?: string | null;
  errorMessage?: string | null;
}

export interface CodexServiceTierAdaptation {
  requestedTier: string;
  sentTier: 'default' | 'priority' | 'ultrafast';
  reason: 'official_default_only' | 'member_speed' | 'gateway_default';
}

export interface CodexHistoryShape {
  inputItems: number;
  messages: number;
  toolCalls: number;
  toolOutputs: number;
  compactionItems: number;
  hasPreviousResponse: boolean;
  hasCompactionControl: boolean;
}

export interface CodexResponsesHistoryRejection {
  client: CodexHistoryShape;
  upstream: CodexHistoryShape;
  compactionRequest: boolean;
  rebuiltHistory: boolean;
  recoveredContinuation: boolean;
}

export interface CodexRequestReasoning {
  mode: string;
  source?: 'persistent' | 'effort' | 'chat_effort' | 'output_effort' | 'thinking' | null;
  configurationEffort?: string | null;
}

export interface CodexLocalAccessRequestAttempt {
  clientOutcome?: { status: number; code: string; localRejection: boolean } | null;
  accountQuotaNote?: string;
  clientReasoning?: CodexRequestReasoning | null;
  upstreamReasoning?: CodexRequestReasoning | null;
  sessionAffinity?: {
    source: 'assigned' | 'reused' | 'parent' | 'pinned';
    /** Only the last routed attempt is checked against the running gateway. */
    active?: boolean | null;
  } | null;
  imageRequest?: {
    requestedModel?: string;
    upstreamModel: string;
    responsesModel?: string;
    upstreamStatus?: number;
  };
  upstreamRequestBytes?: number | null;
  requestSize?: {
    totalBytes: number;
    inputBytes: number;
    toolsBytes: number;
    instructionsBytes: number;
  } | null;
  overloadRetry?: { retry: number; waitMs: number; recoveryMs: number } | null;
  quotaFailover?: 'switched' | 'selectedAccount' | 'historyUnavailable' | 'noCandidate'
    | 'retryLimit' | 'notReplayable' | 'selectionFailed' | null;
  responsesHistoryRejection?: CodexResponsesHistoryRejection | null;
  serviceTierAdaptation?: CodexServiceTierAdaptation | null;
  authorizationRoute?: 'official' | 'local_gateway' | null;
  authorizationFallback?: CodexAuthorizationFallbackTrace | null;
  upstreamRequestId?: string | null;
  responseModel?: string | null;
  clientSentTopP?: boolean;
  observedTopP?: number | null;
  topPDriftWarning?: boolean;
  sequence: number;
  transportError?: string | null;
  transportPoolRetired?: boolean | null;
  transportHttp1Fallback?: boolean | null;
  upstreamHttpVersion?: string | null;
  accountId: string;
  accountEmail?: string | null;
  modelId: string;
  transport: string;
  startedAtMs: number;
  latencyMs: number;
  status?: number | null;
  success: boolean;
  errorCategory?: string | null;
  errorMessage?: string | null;
  failurePhase?: string | null;
  capabilityFallback?: CodexCapabilityFallbackTrace | null;
  /** Actual headers prepared for this upstream attempt, independent of body recording. */
  upstreamIdentityCaptured?: boolean;
  upstreamSessionId?: string | null;
  upstreamThreadId?: string | null;
  /** Additional headers were observed separately from legacy Session/Thread capture. */
  upstreamIdentityMetadataCaptured?: boolean;
  upstreamInstallationId?: string | null;
  upstreamChatgptAccountId?: string | null;
  /** Local selected-account snapshot, not proof that any header was sent. */
  accountIdentity?: {
    version: number;
    scope: string;
    installationId: string;
    revision: number;
  } | null;
}

export interface CodexLocalAccessRequestPayload {
  stage: string;
  attemptSequence?: number | null;
  transport: string;
  contentType: string;
  headers?: Record<string, string>;
  body: string;
  truncated: boolean;
  originalBytes: number;
  sha256: string;
}

export interface CodexLocalAccessRequestDetail {
  requestId: string;
  firstResponseMs?: number | null;
  failurePhase?: string | null;
  /** Absent/false on historical records; never inferred from body or requestId. */
  clientIdentityCaptured?: boolean;
  clientSessionId?: string | null;
  clientThreadId?: string | null;
  clientIdentityMetadataCaptured?: boolean;
  clientInstallationId?: string | null;
  clientChatgptAccountId?: string | null;
  attempts: CodexLocalAccessRequestAttempt[];
  payloads: CodexLocalAccessRequestPayload[];
  capturedAtMs: number;
  truncated: boolean;
}

export interface CodexLocalAccessRequestLogQuery {
  page: number;
  pageSize: number;
  statsRange?: "daily" | "weekly" | "monthly" | null;
  startAt?: number | null;
  endAt?: number | null;
  modelQuery?: string | null;
  accountQuery?: string | null;
  accountNameMatches?: string[];
  /** Exact identity filters for contextual navigation; queries remain free text. */
  accountId?: string | null;
  accountIds?: string[];
  apiKeyId?: string | null;
  apiKeyQuery?: string | null;
  instanceQuery?: string | null;
  sourceKind?: string | null;
  peerIp?: string | null;
  sessionQuery?: string | null;
  gatewayMode?: CodexLocalAccessGatewayMode | null;
  requestKind?: CodexLocalAccessRequestKind | null;
  success?: boolean | null;
  errorCategory?: string | null;
  minTotalTokens?: number | null;
}

export interface CodexLocalAccessAccountCooldown {
  modelId: string;
  nextRetryAt: number;
  remainingMs: number;
  reason: string;
}

export interface CodexLocalAccessAccountHealth {
  accountId: string;
  email: string;
  available: boolean;
  consecutiveFailures: number;
  lastSuccessAt: number | null;
  lastFailureAt: number | null;
  lastFailureStatus: number | null;
  lastFailureCategory: string | null;
  lastFailureMessage: string | null;
  imageGenerationStatus: CodexLocalAccessImageGenerationStatus;
  imageGenerationCheckedAt: number | null;
  schedulerAvailable: boolean | null;
  schedulerReason: string | null;
  schedulerNextRetryAt: number | null;
  cooldowns: CodexLocalAccessAccountCooldown[];
  /** Latest passively observed top_p from a request without client top_p. */
  lastObservedTopP?: number | null;
  lastObservedTopPAt?: number | null;
  /** Warning-only flag; never disables or cools down the account. */
  topPDriftWarning?: boolean;
}

export interface CodexLocalAccessAccountPoolHealth {
  /** Absent for diagnostic snapshots from older hosts. */
  requestId?: string;
  apiKeyId: string;
  apiKeyLabel: string;
  provider: string;
  model: string;
  requestKind: string;
  errorCode: string;
  errorMessage: string;
  diagnosticAvailable: boolean;
  candidateAuths: number;
  scopedAuths: number;
  availableAuths: number;
  unavailableAuths: number;
  modelExcludedAuths: number;
  quotaReservedAuths: number;
  imagePolicyBlockedAuths: number;
  accountStatuses: CodexLocalAccessAccountPoolMemberHealth[];
  /** 账号范围/候选筛选诊断；不表示账号凭据或健康状态异常。 */
  scopeDiagnostics?: CodexLocalAccessAccountPoolScopeDiagnostic[];
  lastFailureAt: number;
}

export interface CodexLocalAccessAccountPoolScopeDiagnostic {
  accountId: string;
  accountEmail: string;
  reasonCode: string;
}

export interface CodexLocalAccessAccountPoolMemberHealth {
  accountId: string;
  accountEmail: string;
  available: boolean;
  reasonCode: string;
  reasonMessage: string;
}

export interface CodexLocalAccessProfileAttachment {
  profileDir: string;
  attached: boolean;
  configAttached: boolean;
  authAttached: boolean;
  modelProvider: string | null;
  baseUrl: string | null;
  expectedBaseUrl: string | null;
  error: string | null;
}

export interface CodexLocalAccessQuotaReserveStatus {
  accountId: string;
  snapshotUpdatedAt: number | null;
  snapshotFresh: boolean;
  blocked: boolean;
  warning: boolean;
  effectiveWindow: "hourly" | "weekly" | null;
  effectiveRemainingPercent: number | null;
  effectiveReservePercent: number | null;
  strict?: boolean;
  safetyMarginPercent?: number;
  inFlight?: number;
  awaitingConfirmation?: boolean;
}

export interface CodexServiceMemberAccess {
  sourceAccountId: string;
  accountId: string;
  mode: 'codex' | 'official';
  paused: boolean;
}

export interface WorkbuddyCliCreditGroup {
  kind: 'planBase' | 'planBonus' | 'benefit' | 'addon';
  remaining: number;
  total: number | null;
  resetAtMs: number | null;
  expiresAtMs: number | null;
}

export interface WorkbuddyCliCredits {
  groups?: WorkbuddyCliCreditGroup[];
  planType?: string | null;
  /** Changes on queue, identity and freshness transitions, not only successful billing requests. */
  revision?: number;
  queued?: boolean;
  remaining: number | null;
  expiring24h: number | null;
  nextExpiryAt: number | null;
  updatedAt: number | null;
  stale: boolean;
  refreshing: boolean;
  error: string | null;
}

export interface WorkbuddyCliMember {
  memberId: string;
  inPool: boolean;
  setupError: string | null;
  credits?: WorkbuddyCliCredits | null;
}

export interface WorkbuddyCliCreditRow {
  memberId: string;
  credits: WorkbuddyCliCredits;
}

export interface CodexLocalAccessState {
  projectStateDeferred?: boolean;
  terminalLaunchError?: string;
  /** Present only when this build routes WorkBuddy through a standalone CLI. */
  workbuddyCli?: {
    memberId: string | null;
    inPool: boolean;
    version: string | null;
    setupError: string | null;
    /** In the same order as the local CLI sign-in entries. */
    members?: WorkbuddyCliMember[];
  } | null;
  collection: CodexLocalAccessCollection | null;
  /** Logical source identity is separate from the credential endpoint. */
  serviceMembers?: CodexServiceMemberAccess[];
  running: boolean;
  preparing: boolean;
  preparationTotal: number;
  preparationCompleted: number;
  recovering?: boolean;
  recoveryAttempt?: number;
  recoveryTotal?: number;
  refreshingAccounts: boolean;
  accountRefreshTotal: number;
  accountRefreshCompleted: number;
  defaultProfile: CodexLocalAccessProfileAttachment | null;
  apiPortUrl: string | null;
  baseUrl: string | null;
  lanBaseUrl: string | null;
  modelIds: string[];
  modelPricingPresets: CodexLocalAccessModelPricing[];
  lastError: string | null;
  memberCount: number;
  statsSnapshotPending?: boolean;
  stats: CodexLocalAccessStats;
  accountHealth: CodexLocalAccessAccountHealth[];
  accountPoolHealth: CodexLocalAccessAccountPoolHealth[];
  /** 手动恢复后仍在抑制窗口内的账号：异常列表里临时隐藏这些账号的行。 */
  recoverySuppressedAccountIds?: string[];
  quotaReserveStatus: CodexLocalAccessQuotaReserveStatus | null;
}

export interface CodexLocalAccessMemberSaveResult extends CodexLocalAccessState {
  skippedAccounts: CodexLocalAccessAppendAccountSkipped[];
}

export interface CodexLocalAccessAppendAccountSkipped {
  accountId: string;
  /** Eligibility or per-member catalog discovery error. */
  reason: string;
}

export interface CodexLocalAccessAppendAccountsResult {
  state: CodexLocalAccessState;
  syncedAccountIds: string[];
  addedAccountIds: string[];
  skippedAccounts: CodexLocalAccessAppendAccountSkipped[];
}

export interface CodexLocalAccessTestResult {
  modelId: string | null;
  latencyMs: number | null;
  output: string | null;
  failure: CodexLocalAccessTestFailure | null;
}

export interface CodexLocalAccessTestFailure {
  title: string;
  stage: string;
  cause: string;
  suggestion: string;
  status: number | null;
  modelId: string | null;
  detail: string | null;
  gatewayOutput: string | null;
}

export interface CodexLocalAccessChatMessage {
  role: "system" | "user" | "assistant";
  content: string;
}

export interface CodexLocalAccessChatResult {
  modelId: string;
  latencyMs: number | null;
  output: string | null;
  failure: CodexLocalAccessTestFailure | null;
}

export type CodexLocalAccessChatStreamEvent =
  | {
      sessionId: string;
      type: "delta";
      content?: string;
      reasoning?: string;
    }
  | {
      sessionId: string;
      type: "done";
      modelId: string;
      latencyMs: number | null;
      imageDataUrl?: string;
    }
  | {
      sessionId: string;
      type: "error";
      failure: CodexLocalAccessTestFailure;
    };

export interface CodexLocalAccessPortCleanupResult {
  killedCount: number;
  state: CodexLocalAccessState;
}

export type CodexInstanceGatewayKind =
  | "providerGateway"
  | "mixedModel"
  | "boundOauth";

export type CodexInstanceGatewayStatus =
  | "running"
  | "unreachable"
  | "portConflict"
  | "stopped"
  | "notStarted";

/** 实例级本地网关的运行态快照，仅用于只读展示。 */
export interface CodexInstanceGatewayView {
  id: string;
  kind: CodexInstanceGatewayKind;
  runtimeId: string;
  profileDir: string;
  instanceId: string;
  instanceName: string;
  isDefault: boolean;
  accountId: string | null;
  accountLabel: string | null;
  bindHost: string;
  port: number | null;
  baseUrl: string | null;
  wireApi: string | null;
  upstreamModels: string[];
  status: CodexInstanceGatewayStatus;
  managed: boolean;
  logApiKeyId: string;
  lastError: string | null;
}
