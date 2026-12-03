export type T3CodeUsageProviderKind =
  | 'claude'
  | 'codex'
  | 'grok'
  | 'cursor'
  | 'opencode'
  | 'antigravity'
  | 'pi'
  | 'muse'
  | string;

export type T3CodeUsageRangeDays = 1 | 7 | 30 | 90;
export type T3CodeUsageMetricMode = 'cost' | 'tokens';
export type T3CodeUsageSourceScope = 'all' | 't3_only';

export interface T3CodeUsageTokenTotals {
  uncachedInputTokens: number;
  cachedInputTokens: number;
  cacheCreationTokens: number;
  outputTokens: number;
  reasoningTokens: number;
}

export interface T3CodeUsageCategoryCost {
  input: number;
  cacheRead: number;
  cacheWrite: number;
  output: number;
}

export interface T3CodeUsageBucket {
  day: string;
  hourStart?: string;
  provider: T3CodeUsageProviderKind;
  model: string;
  sourcePath?: string;
  totals: T3CodeUsageTokenTotals;
  costUsd: number;
  cacheSavingsUsd: number;
  categoryCostUsd?: T3CodeUsageCategoryCost;
  fastCostUsd?: number;
  ultrafastCostUsd?: number;
  speedPremiumUsd?: number;
  costSource?: 'providerReported' | 'modelPriced' | 'unpriced';
  records: number;
  unpricedRecords: number;
  unpricedTokens?: number;
  sessions: number;
}

export interface T3CodeUsageSource {
  fingerprint: {
    hostId: string;
    provider: T3CodeUsageProviderKind;
    resolvedHomePath: string;
    volumeId: string;
    physicalSourceId?: string;
  };
  status: 'ok' | 'missing' | 'partial' | 'failed';
  scannedFiles: number;
  skippedFiles: number;
  malformedRecords: number;
  distinctSessions: number;
  message: string | null;
  refreshing?: boolean;
}

export interface T3CodeUsageAccessRequest {
  instanceId: string;
  driver: string;
  provider: T3CodeUsageProviderKind;
  paths: string[];
}

export interface T3CodeUsageSummary {
  contractVersion: number;
  readAt: string;
  timeZone: string;
  sinceDay: string;
  untilDay: string;
  buckets: T3CodeUsageBucket[];
  sources: T3CodeUsageSource[];
  pricing?: {
    status: 'fresh' | 'cached' | 'unavailable';
    source: string;
    fetchedAt: string | null;
    knownModels: number;
  };
  scanDurationMs?: number;
  accessRequests?: T3CodeUsageAccessRequest[];
}

export interface T3CodeUsageQuery {
  instanceId?: string;
  rangeDays: T3CodeUsageRangeDays;
  timeZone?: string;
  sinceDay?: string;
  untilDay?: string;
  sinceTime?: string;
  untilTime?: string;
  provisional?: boolean;
  cacheOnly?: boolean;
}

export interface T3CodeUsageResponse {
  instanceId: string;
  stateDir: string;
  t3Running: boolean;
  liveConnected: boolean;
  fromCache: boolean;
  fetchedAt: number | null;
  summary: T3CodeUsageSummary | null;
  error: string | null;
}
