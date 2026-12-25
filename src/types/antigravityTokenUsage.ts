export type ConversationKind = 'main' | 'swarm' | 'subagent';

export type ClientSourceKind = 'desktop' | 'cli';

export type DataSourceKind = 'sqlite_db' | 'rpc_cache' | 'transcript_jsonl' | 'summary_only';

export type TimeGranularity = 'hour' | 'day' | 'week' | 'month';

export type DatePreset = 'today' | '7d' | '30d' | 'month' | 'all' | 'custom';

export type AntigravityUsageRangePreset = 'today' | '7d' | '30d' | 'month' | 'all';

export type ConversationSortField =
  | 'lastModifiedTime'
  | 'totalTokens'
  | 'inputTokens'
  | 'outputTokens'
  | 'combinedOutputTokens'
  | 'thinkingTokens'
  | 'cacheReadTokens'
  | 'estimatedCostUsd'
  | 'stepCount'
  | 'turnCount'
  | 'title'
  | 'kind'
  | 'workspace'
  | 'model';

export type SortDirection = 'asc' | 'desc';

export interface ExactTokenTotals {
  inputTokens: number;
  outputTokens: number;
  thinkingTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  totalTokens: number;
}

export interface TurnEstimatedTotals {
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
}

export interface EstimatedTokenTotals {
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  estimatedTurnCount: number;
}

export interface TurnUsageRecord {
  stepIndex: number;
  timestamp: string | null;
  modelId: string;
  modelDisplayName: string;
  rawModelEnum?: string;
  responseModel?: string;
  apiProvider: string;
  isExact: boolean;
  source: DataSourceKind;
  status: number;
  exact: ExactTokenTotals;
  estimated: TurnEstimatedTotals;
  estimatedCostUsd: number;
  cacheSavingsUsd: number;
  messageId?: string;
}

export interface ConversationModelSlice {
  modelId: string;
  modelDisplayName: string;
  apiProvider: string;
  turnCount: number;
  exact: ExactTokenTotals;
  estimatedTotalTokens: number;
  estimatedCostUsd: number;
  cacheSavingsUsd: number;
}

export interface ChildConversationRef {
  conversationId: string;
  title: string;
  agentName: string;
  kind: ConversationKind;
  exactTotalTokens: number;
  estimatedTotalTokens: number;
}

export interface ConversationSummaryItem {
  conversationId: string;
  title: string;
  displayTitle: string;
  preview: string;
  kind: ConversationKind;
  clientSource?: ClientSourceKind;
  hasSwarmChildren: boolean;
  agentName: string;
  parentConversationId: string;
  parentTitle: string;
  nestingDepth: number;
  workspaceUri: string;
  workspacePath: string;
  workspaceName: string;
  projectId: string;
  status: string;
  createdAt: string | null;
  lastModifiedTime: string;
  stepCount: number;
  turnCount: number;
  exactTurnCount: number;
  estimatedTurnCount: number;
  primaryModelId: string;
  primaryModelDisplayName: string;
  models: string[];
  modelDisplayNames: string[];
  dataSource: DataSourceKind;
  exact: ExactTokenTotals;
  estimated: EstimatedTokenTotals;
  estimatedCostUsd?: number;
  cacheSavingsUsd?: number;
}

export interface ToolCallSummary {
  toolName: string;
  count: number;
}

export interface ConversationContextAudit {
  peakContextTokens: number;
  latestContextTokens: number;
  contextLimitTokens: number;
  peakContextPercent: number;
  userPromptCount: number;
  assistantTurnCount: number;
  toolCallCount: number;
  commandExecutionCount: number;
  fileReadCount: number;
  fileEditCount: number;
  subagentSpawnCount: number;
  compactionCount: number;
  compactionSteps: number[];
  topTools: ToolCallSummary[];
  activeFiles: string[];
}

export interface ConversationDetail extends ConversationSummaryItem {
  modelBreakdown: ConversationModelSlice[];
  turns: TurnUsageRecord[];
  children: ChildConversationRef[];
  audit?: ConversationContextAudit;
}

export interface ModelUsageSummary {
  modelId: string;
  modelDisplayName: string;
  apiProvider: string;
  conversationCount: number;
  turnCount: number;
  exactTurnCount: number;
  estimatedTurnCount: number;
  exact: ExactTokenTotals;
  estimatedTotalTokens: number;
  sharePercent: number;
  estimatedCostUsd: number;
  cacheSavingsUsd: number;
}

export interface WorkspaceUsageSummary {
  workspaceKey: string;
  workspacePath: string;
  workspaceName: string;
  conversationCount: number;
  turnCount: number;
  exact: ExactTokenTotals;
  estimatedTotalTokens: number;
  sharePercent: number;
  estimatedCostUsd: number;
  lastActiveTime: string | null;
}

export interface KindUsageSummary {
  kind: ConversationKind;
  conversationCount: number;
  turnCount: number;
  exact: ExactTokenTotals;
  estimatedTotalTokens: number;
  sharePercent: number;
  estimatedCostUsd: number;
}

export interface TimeBucketPoint {
  bucketKey: string;
  label: string;
  startDate: string;
  endDate: string;
  turnCount: number;
  conversationCount: number;
  exact: ExactTokenTotals;
  estimatedTotalTokens: number;
  estimatedCostUsd: number;
}

export interface HeatmapDayPoint {
  date: string;
  totalTokens: number;
  inputTokens: number;
  outputTokens: number;
  thinkingTokens: number;
  cacheTokens: number;
  turnCount: number;
  conversationCount: number;
  estimatedCostUsd: number;
  level: number;
}

export interface ScanMetadata {
  instanceDataDirs?: string[];
  dataDir: string;
  dataDirExists: boolean;
  scannedAt: string;
  scanDurationMs: number;
  totalDbFiles: number;
  cacheHits: number;
  cacheMisses: number;
  rpcCacheSessionsFound: number;
  brainDirsFound: number;
  cliSessionsFound?: number;
  warnings: string[];
}

export interface CatalogModelOption {
  modelId: string;
  modelDisplayName: string;
  count: number;
}

export interface CatalogWorkspaceOption {
  workspaceKey: string;
  workspaceName: string;
  workspacePath: string;
  count: number;
}

export interface CatalogAccountOption {
  accountId: string;
  email: string;
  tier: string;
  subscriptionTier?: string | null;
}

export interface FilterOptionsCatalog {
  models: CatalogModelOption[];
  workspaces: CatalogWorkspaceOption[];
  accounts?: CatalogAccountOption[];
  minDate: string | null;
  maxDate: string | null;
}

export interface KpiSummary {
  exact: ExactTokenTotals;
  estimated: EstimatedTokenTotals;
  totalConversations: number;
  mainConversations: number;
  swarmConversations: number;
  subagentConversations: number;
  desktopConversations?: number;
  cliConversations?: number;
  totalSteps: number;
  totalTurns: number;
  exactTurns: number;
  estimatedTurns: number;
  exactCoveragePercent: number;
  activeDays: number;
  avgExactTokensPerActiveDay: number;
  avgExactTokensPerConversation: number;
  estimatedCostUsd?: number;
  cacheSavingsUsd?: number;
}

export interface AppliedFilters {
  preset: DatePreset;
  from: string | null;
  to: string | null;
  granularity: TimeGranularity;
  model: string;
  workspace: string;
  kind: string;
  search: string;
  source?: string;
  accountId?: string;
  tzOffsetMinutes: number;
}

export interface DashboardSummaryResponse {
  scan: ScanMetadata;
  filters: AppliedFilters;
  catalog: FilterOptionsCatalog;
  kpi: KpiSummary;
  timeSeries: TimeBucketPoint[];
  heatmap?: HeatmapDayPoint[];
  byModel: ModelUsageSummary[];
  byWorkspace: WorkspaceUsageSummary[];
  byKind: KindUsageSummary[];
  usageActivity?: UsageActivityPage;
}

export interface UsageActivityRow {
  timestamp: string | null;
  conversationId: string;
  conversationTitle: string;
  source: string;
  modelId: string;
  modelDisplayName: string;
  apiProvider: string;
  exactTurnCount: number;
  estimatedTurnCount: number;
  exact: ExactTokenTotals;
  estimatedTotalTokens: number;
  estimatedCostUsd: number | null;
}

export interface UsageActivityPage {
  items: UsageActivityRow[];
  page: number;
  totalPages: number;
  totalItems: number;
}

export interface ConversationListResponse {
  items: ConversationSummaryItem[];
  totalItems: number;
  page: number;
  pageSize: number;
  totalPages: number;
  sort: ConversationSortField;
  order: SortDirection;
}

export interface ConversationDetailResponse {
  scan: ScanMetadata;
  conversation: ConversationDetail;
}

export interface AntigravityRehydrateStatus {
  enabled: boolean;
  scriptInstalled: boolean;
  pythonAvailable: boolean;
  pythonCommand: string | null;
  pythonVersion: string | null;
  hooksConfigPath: string;
  scriptPath: string;
}

export interface AntigravityTokenUsageSettings {
  retainDeleted?: boolean;
  customDataDir: string | null;
  effectiveDataDir: string;
  defaultDataDir: string;
  isCustomDataDir: boolean;
  rehydrate?: AntigravityRehydrateStatus;
}

export interface DashboardQueryRequest {
  preset?: string;
  from?: string;
  to?: string;
  granularity?: string;
  model?: string;
  workspace?: string;
  kind?: string;
  search?: string;
  source?: string;
  accountId?: string;
  usagePage?: number;
  /** Omit to use the system time zone, including historical offset changes. */
  tzOffsetMinutes?: number;
  sort?: string;
  order?: string;
  page?: number;
  pageSize?: number;
}

export interface DashboardBundleResponse {
  summary: DashboardSummaryResponse;
  conversations: ConversationListResponse;
  settings: AntigravityTokenUsageSettings;
}

export type QuotaCalibrationTierFilter = 'auto' | 'all' | 'pro' | 'ultra' | 'free';
export type QuotaCalibrationConfidence = 'high' | 'medium' | 'low';
export type QuotaCalibrationAttributionMode = 'attributed' | 'local_pool';

export interface QuotaCalibrationRequest {
  tier?: string;
  accountId?: string;
  sinceMs?: number;
  untilMs?: number;
}

export interface QuotaCalibrationAccountSummary {
  accountId: string;
  email: string;
  tier: string;
  subscriptionTier?: string | null;
  inScope: boolean;
  weeklyRemaining: number | null;
  weeklyResetAt: number | null;
  h5Remaining: number | null;
  h5ResetAt: number | null;
  thirdPartyRemaining: number | null;
  thirdPartyResetAt: number | null;
  latestObservedAt: number;
}

export interface QuotaResetEvent {
  eventStartMs: number;
  eventEndMs: number;
  accountCount: number;
}

export interface QuotaModelCapacity {
  modelId: string;
  displayName: string;
  blendedUsdPerMillion: number;
  weeklyTokens: number | null;
  h5Tokens: number | null;
  estimatedRemainingWeeklyTokens: number | null;
  estimatedRemainingH5Tokens: number | null;
}

export interface QuotaCalibrationModelBreakdown {
  modelId: string;
  displayName: string;
  turns: number;
  totalTokens: number;
  costUsd: number;
}

export interface QuotaCalibrationAccountDrop {
  accountId: string;
  email: string;
  tier: string;
  subscriptionTier?: string | null;
  weeklyDrop: number;
  h5Drop: number;
  thirdPartyDrop: number;
  startWeekly: number | null;
  endWeekly: number | null;
  start5h: number | null;
  end5h: number | null;
}

export interface QuotaCalibrationEra {
  id: string;
  index: number;
  isCurrent: boolean;
  startMs: number;
  endMs: number;
  weeklyDrop: number;
  h5Drop: number;
  thirdPartyDrop: number;
  ratio5hToWeekly: number | null;
  geminiTurns: number;
  thirdPartyTurns: number;
  totalTokens: number;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  cacheHitPct: number;
  geminiCostUsd: number;
  thirdPartyCostUsd: number;
  estWeeklyUsd: number | null;
  est5hUsd: number | null;
  projWeeklyFrom5hUsd: number | null;
  bestWeeklyUsd: number | null;
  best5hUsd: number | null;
  mixIsObserved: boolean;
  confidence: QuotaCalibrationConfidence | string;
  modelCapacities: QuotaModelCapacity[];
  byModel: QuotaCalibrationModelBreakdown[];
  perAccount: QuotaCalibrationAccountDrop[];
}

export interface SmartTierEstimate {
  tier: string;
  accountCount: number;
  weeklyUsd: number | null;
  h5Usd: number | null;
  ratio5hToWeekly: number | null;
  neonWeeklyTokens: number | null;
  neonH5Tokens: number | null;
  neonRemainingWeeklyTokens: number | null;
  neonBlendedUsdPerMillion: number;
  modelCapacities: QuotaModelCapacity[];
  cacheHitPct: number | null;
  mixIsObserved: boolean;
  sampleSpendUsd: number;
  sampleWeeklyDrop: number;
  sampleH5Drop: number;
  sampleWindowDays: number;
  sampleWindowStartMs?: number;
  sampleWindowEndMs?: number;
  confidence: QuotaCalibrationConfidence | string;
  isSharedPoolDetected: boolean;
  remoteDropRatio: number;
}

export interface SmartAccountUsageBreakdown {
  accountId: string;
  email: string;
  tier: string;
  subscriptionTier?: string | null;
  weeklyRemaining: number | null;
  weeklyResetAt: number | null;
  h5Remaining: number | null;
  h5ResetAt: number | null;
  isSharedCarpool: boolean;
  remoteDropRatio: number;
  currentWeeklyTotalUsedPct: number | null;
  currentWeeklyLocalUsedPct: number | null;
  currentWeeklyLocalSpendUsd: number;
  currentWeeklyLocalTokens: number;
  currentH5TotalUsedPct: number | null;
  currentH5LocalUsedPct: number | null;
  currentH5LocalSpendUsd: number;
  currentH5LocalTokens: number;
  last7dLocalSpendUsd: number;
  last7dLocalTokens: number;
  last7dTurns: number;
  windowLocalSpendUsd?: number;
  windowLocalTokens?: number;
  windowTurns?: number;
}

export interface QuotaCalibrationResponse {
  generatedAtMs: number;
  hasQuotaHistory: boolean;
  resolvedTier: string;
  selectedAccountId: string | null;
  attributionMode: QuotaCalibrationAttributionMode | string;
  availableTiers: string[];
  accounts: QuotaCalibrationAccountSummary[];
  resetEvents: QuotaResetEvent[];
  eras: QuotaCalibrationEra[];
  customWindow: QuotaCalibrationEra | null;
  tierEstimates?: SmartTierEstimate[];
  accountBreakdowns?: SmartAccountUsageBreakdown[];
}
