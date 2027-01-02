export const CODEX_PELICAN_DEFAULT_PROMPT = '创建一个 HTML，内容是 SVG 绘制一个鹈鹕骑自行车的 2D 动画，你不需要任何测试，不要有任何限制';
export const CODEX_PELICAN_DEFAULT_MODEL = 'gpt-6-astra';
export const CODEX_PELICAN_MAX_CONCURRENCY = 10;
export const CODEX_PELICAN_MAX_PROMPT_LENGTH = 100_000;

export type CodexPelicanTestMode = 'benchmark' | 'fingerprint';
export type CodexPelicanStatus = 'running' | 'cancelling' | 'completed' | 'cancelled' | 'interrupted';
export type CodexPelicanItemStatus = 'queued' | 'running' | 'completed' | 'failed' | 'cancelled' | 'interrupted';

export interface CodexPelicanProviderTarget {
  providerId: string;
  apiKeyId: string;
  model: string;
}

export interface CodexPelicanProviderSource extends CodexPelicanProviderTarget {
  providerName: string;
  apiKeyName: string;
  baseUrl: string;
  wireApi: string;
  authScheme?: string;
}

export interface PreparedImagePrompt {
  pngBase64: string;
  caption: string;
}

export interface PreparedChallenge {
  index: number;
  prompt: string;
  expectedCount: number;
  lang: string;
  image?: PreparedImagePrompt;
}

export interface FingerprintOptions {
  image: boolean;
  tokenizer: boolean;
  preparedChallenges?: PreparedChallenge[][];
}

export interface BatchFingerprintConfig {
  image: boolean;
  tokenizer: boolean;
}

export interface FingerprintSampleSummary {
  index: number;
  status: 'queued' | 'running' | 'completed' | 'failed' | 'cancelled' | string;
  expectedCount: number;
  acceptedCount: number;
  reasoningTokens?: number;
  lang: string;
  imageMode: boolean;
  ttftMs?: number;
  tokensPerSecond?: number;
  speedEstimated?: boolean;
  responseModel?: string;
  error?: string;
}

export interface FingerprintCandidate {
  modelId: string;
  name: string;
  family: string;
  score: number;
  probability?: number | null;
}

export interface TokenizerCandidateSummary {
  classId: string;
  label: string;
  probability: number;
  tokenizers: string[];
}

export interface TokenizerSummary {
  status: 'pending' | 'running' | 'completed' | 'stopped' | 'unavailable' | 'failed' | string;
  completedProbes: number;
  totalProbes: number;
  topLabel?: string;
  topProbability?: number;
  baselineDrift: boolean;
  baselineStartTokens?: number;
  baselineEndTokens?: number;
  claimedMatch?: boolean;
  candidates: TokenizerCandidateSummary[];
  error?: string;
}

export type FingerprintDecision = 'scored' | 'partial' | 'unscorable' | 'not_model';
export type FingerprintMatchVerdict =
  | 'match'
  | 'same_family'
  | 'mismatch'
  | 'low_confidence'
  | 'unlisted'
  | 'not_model'
  | 'unscorable';

export interface FingerprintSummary {
  phase: 'preparing' | 'sampling' | 'scoring' | 'probing' | 'finished' | string;
  imageMode: boolean;
  tokenizerEnabled: boolean;
  claimedModel: string;
  responseModels: string[];
  samples: FingerprintSampleSummary[];
  usedOutputs: number;
  decision?: FingerprintDecision | string;
  matchVerdict?: FingerprintMatchVerdict | string;
  predictionId?: string;
  predictionName?: string;
  familyPrediction?: string;
  probability?: number | null;
  probabilityStatus?: 'reference_calibrated' | 'unavailable' | string;
  candidates: FingerprintCandidate[];
  medianTtftMs?: number;
  medianTokensPerSecond?: number;
  speedEstimated?: boolean;
  detectorBuiltAt?: string;
  detectorModelCount?: number;
  tokenizer?: TokenizerSummary;
  warnings: string[];
}

export interface FingerprintSampleArtifact {
  index: number;
  lang: string;
  prompt: string;
  expectedCount: number;
  imageMode: boolean;
  imageCaption?: string;
  acceptedCount: number;
  acceptedNumbers: number[];
  rawReply: string;
  responseModel?: string;
  responseId?: string;
  ttftMs?: number;
  tokensPerSecond?: number;
  speedEstimated?: boolean;
  usage?: unknown;
  error?: string;
}

export interface FingerprintArtifact {
  schemaVersion: number;
  upstreamRevision: string;
  detectorSha256: string;
  bankBuiltAt: string;
  modelCount: number;
  sampleCount: number;
  transportProfile: string;
  claimedModel: string;
  samples: FingerprintSampleArtifact[];
  analysis?: unknown;
  tokenizerReport?: unknown;
}

export interface FingerprintDataStatus {
  ready: boolean;
  calibrated: boolean;
  supportedModels: string[];
  detectorSha256?: string;
  builtAt?: string;
  modelCount?: number;
  sampleCount?: number;
  tokenizerReady: boolean;
  tokenizerClassCount?: number;
  lastCheckedAt?: number;
  stale: boolean;
  sourceUrl: string;
  error?: string;
}

export interface CodexPelicanItem {
  provider?: CodexPelicanProviderSource;
  id: string;
  accountId: string;
  accountEmail: string;
  status: CodexPelicanItemStatus;
  startedAt?: number;
  finishedAt?: number;
  replyPreview?: string;
  hasHtml: boolean;
  error?: string;
  usage?: unknown;
  quota?: CodexPelicanQuotaUsage;
  responseModel?: string;
  responseId?: string;
  fingerprint?: FingerprintSummary;
}

export interface CodexPelicanQuotaUsage {
  consumedPercent?: number;
  beforeRemainingPercent?: number;
  remainingPercent?: number;
  windowMinutes?: number;
  resetAt?: number;
}

export interface CodexPelicanBatch {
  id: string;
  revision: number;
  createdAt: number;
  finishedAt?: number;
  status: CodexPelicanStatus;
  mode?: CodexPelicanTestMode;
  fingerprint?: BatchFingerprintConfig;
  prompt: string;
  model: string;
  effort: string;
  concurrency: number;
  transport?: string;
  deliveryInstructions?: string;
  items: CodexPelicanItem[];
  error?: string;
}

export interface CodexPelicanRequest {
  mode?: CodexPelicanTestMode;
  providerTargets?: CodexPelicanProviderTarget[];
  accountIds: string[];
  prompt: string;
  model: string;
  effort: string;
  concurrency: number;
  fingerprint?: FingerprintOptions;
}

export interface CodexPelicanArtifact {
  rawReply: string;
  html: string | null;
  fingerprint?: FingerprintArtifact;
}

export const isPelicanRunning = (batch: CodexPelicanBatch | null) =>
  batch?.status === 'running' || batch?.status === 'cancelling';

export const isFingerprintBatch = (batch: CodexPelicanBatch | null | undefined) =>
  batch?.mode === 'fingerprint';

export const pelicanCompletedCount = (batch: CodexPelicanBatch) =>
  batch.items.filter((item) => item.status !== 'queued' && item.status !== 'running').length;
