import type {
  T3CodeUsageAccessRequest,
  T3CodeUsageProviderKind,
  T3CodeUsageSourceScope,
  T3CodeUsageSummary,
  T3CodeUsageTokenTotals,
} from '../types/t3codeUsage';

export interface T3CodeProviderSummaryRow {
  provider: T3CodeUsageProviderKind;
  costUsd: number;
  totalTokens: number;
  sessions: number;
  records: number;
  costShare: number;
  tokenShare: number;
}

export interface T3CodeModelBreakdownRow {
  model: string;
  provider: T3CodeUsageProviderKind;
  costUsd: number;
  totalTokens: number;
  uncachedInputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  cacheSavingsUsd: number;
  records: number;
  costShare: number;
  tokenShare: number;
}

export interface T3CodeDayBreakdownRow {
  periodKey: string;
  costUsd: number;
  totalTokens: number;
  uncachedInputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  cacheSavingsUsd: number;
  records: number;
  costShare: number;
  tokenShare: number;
}

export interface T3CodeAggregatedUsage {
  totalCostUsd: number;
  totalCacheSavingsUsd: number;
  totalSpeedPremiumUsd: number;
  standardCostUsd: number;
  fastCostUsd: number;
  ultrafastCostUsd: number;
  categoryCost: {
    input: number;
    cacheRead: number;
    cacheWrite: number;
    output: number;
    other: number;
  };
  totals: T3CodeUsageTokenTotals & { totalTokens: number };
  totalSessions: number;
  totalRecords: number;
  malformedRecords: number;
  hasRefreshingSources: boolean;
  activeProviderFilter: string;
  availableProviders: T3CodeUsageProviderKind[];
  providers: T3CodeProviderSummaryRow[];
  periodKeys: string[];
  seriesByProvider: Record<string, { cost: number[]; tokens: number[] }>;
  byModel: T3CodeModelBreakdownRow[];
  byDay: T3CodeDayBreakdownRow[];
  accessRequests: T3CodeUsageAccessRequest[];
}

function isWindowsScopePath(path: string): boolean {
  return /^[a-z]:[\\/]|^[\\/]{2}[^\\/]+[\\/][^\\/]/i.test(path);
}

function normalizePathForScope(raw: string, windows: boolean): string {
  // The usage RPC can report the same Windows directory with a verbatim path prefix.
  const path = windows
    ? raw.replace(/\\/g, '/').toLowerCase()
      .replace(/^\/\/\?\/unc\//, '//')
      .replace(/^\/\/\?\/(?=[a-z]:\/)/, '')
    : raw;
  return path.replace(/\/+$/, '') || '/';
}

export function isSourcePathWithinT3StateDir(
  sourcePath: string | undefined,
  stateDir: string | undefined,
): boolean {
  if (!sourcePath || !stateDir) return false;
  const windows = isWindowsScopePath(stateDir);
  if (windows !== isWindowsScopePath(sourcePath)) return false;

  const normalizedSource = normalizePathForScope(sourcePath, windows);
  const normalizedState = normalizePathForScope(stateDir, windows);
  const descendantPrefix = normalizedState === '/' ? '/' : normalizedState + '/';
  return normalizedSource === normalizedState || normalizedSource.startsWith(descendantPrefix);
}

/**
 * Reasoning tokens are a subset of `outputTokens` in T3 Code's `UsageTokenTotals`
 * contract and must not be added twice.
 */
export function bucketTotalTokens(totals: T3CodeUsageTokenTotals): number {
  return (
    (totals.uncachedInputTokens || 0) +
    (totals.cachedInputTokens || 0) +
    (totals.cacheCreationTokens || 0) +
    (totals.outputTokens || 0)
  );
}

function enumerateDayRange(sinceDay: string, untilDay: string): string[] {
  const start = Date.parse(`${sinceDay}T00:00:00Z`);
  const end = Date.parse(`${untilDay}T00:00:00Z`);
  if (!Number.isFinite(start) || !Number.isFinite(end) || end < start) {
    return [];
  }
  const days: string[] = [];
  const maxDays = 120;
  for (let ms = start; ms <= end && days.length < maxDays; ms += 86_400_000) {
    days.push(new Date(ms).toISOString().slice(0, 10));
  }
  return days;
}

const HOUR_MS = 60 * 60 * 1000;
const ROLLING_HOURS = 24;
const ZONED_ISO_TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:\d{2})$/;

function hourlyChartPeriods(periods: Iterable<string>): string[] {
  const observed = [...periods].sort();
  if (observed.length < 2 || observed.length > ROLLING_HOURS) return observed;

  const byTime = new Map<number, string>();
  for (const period of observed) {
    const time = ZONED_ISO_TIME.test(period) ? Date.parse(period) : NaN;
    if (!Number.isFinite(time) || byTime.has(time)) return observed;
    byTime.set(time, period);
  }

  // T3 Code's rolling buckets share a one-hour grid anchored to the request's
  // start instant. Only fill gaps between reported buckets on that grid.
  const times = [...byTime.keys()].sort((left, right) => left - right);
  const first = times[0];
  const last = times[times.length - 1];
  if (last - first >= ROLLING_HOURS * HOUR_MS || times.some(time => (time - first) % HOUR_MS !== 0)) {
    return observed;
  }

  const result: string[] = [];
  for (let time = first; time <= last; time += HOUR_MS) {
    result.push(byTime.get(time) ?? new Date(time).toISOString());
  }
  return result;
}

export function aggregateT3CodeUsage(
  summary: T3CodeUsageSummary | null,
  options: {
    providerFilter: string;
    sourceScope: T3CodeUsageSourceScope;
    stateDir?: string;
    hourly: boolean;
  },
): T3CodeAggregatedUsage {
  const empty: T3CodeAggregatedUsage = {
    totalCostUsd: 0,
    totalCacheSavingsUsd: 0,
    totalSpeedPremiumUsd: 0,
    standardCostUsd: 0,
    fastCostUsd: 0,
    ultrafastCostUsd: 0,
    categoryCost: { input: 0, cacheRead: 0, cacheWrite: 0, output: 0, other: 0 },
    totals: {
      uncachedInputTokens: 0,
      cachedInputTokens: 0,
      cacheCreationTokens: 0,
      outputTokens: 0,
      reasoningTokens: 0,
      totalTokens: 0,
    },
    totalSessions: 0,
    totalRecords: 0,
    malformedRecords: 0,
    hasRefreshingSources: false,
    activeProviderFilter: 'all',
    availableProviders: [],
    providers: [],
    periodKeys: [],
    seriesByProvider: {},
    byModel: [],
    byDay: [],
    accessRequests: [],
  };

  if (!summary) {
    return empty;
  }

  const scopedSources = options.sourceScope === 'all'
    ? summary.sources
    : summary.sources.filter((source) =>
      isSourcePathWithinT3StateDir(source.fingerprint.resolvedHomePath, options.stateDir));
  const scopedBuckets = options.sourceScope === 'all'
    ? summary.buckets
    : summary.buckets.filter((bucket) =>
      isSourcePathWithinT3StateDir(bucket.sourcePath, options.stateDir));

  const providersInScope = new Set<T3CodeUsageProviderKind>();
  for (const bucket of scopedBuckets) {
    providersInScope.add(bucket.provider);
  }
  for (const source of scopedSources) {
    if (source.distinctSessions > 0 || source.scannedFiles > 0) {
      providersInScope.add(source.fingerprint.provider);
    }
  }

  const activeProviderFilter = providersInScope.has(options.providerFilter)
    ? options.providerFilter
    : 'all';
  const filteredSources = activeProviderFilter === 'all'
    ? scopedSources
    : scopedSources.filter((source) => source.fingerprint.provider === activeProviderFilter);
  const filteredBuckets = activeProviderFilter === 'all'
    ? scopedBuckets
    : scopedBuckets.filter((bucket) => bucket.provider === activeProviderFilter);

  const sourceSessionsByProvider = new Map<string, number>();
  let totalSourceSessions = 0;
  let malformedRecords = 0;
  let hasRefreshingSources = false;

  for (const source of filteredSources) {
    malformedRecords += source.malformedRecords || 0;
    if (source.refreshing) hasRefreshingSources = true;
    const prev = sourceSessionsByProvider.get(source.fingerprint.provider) ?? 0;
    sourceSessionsByProvider.set(
      source.fingerprint.provider,
      prev + (source.distinctSessions || 0),
    );
    totalSourceSessions += source.distinctSessions || 0;
  }

  const providerMap = new Map<
    string,
    { costUsd: number; totalTokens: number; records: number; maxBucketSessions: number }
  >();
  const modelMap = new Map<
    string,
    {
      model: string;
      provider: T3CodeUsageProviderKind;
      costUsd: number;
      totalTokens: number;
      uncachedInputTokens: number;
      cachedInputTokens: number;
      outputTokens: number;
      cacheSavingsUsd: number;
      records: number;
    }
  >();
  const dayMap = new Map<
    string,
    {
      periodKey: string;
      costUsd: number;
      totalTokens: number;
      uncachedInputTokens: number;
      cachedInputTokens: number;
      outputTokens: number;
      cacheSavingsUsd: number;
      records: number;
    }
  >();
  const periodProviderMap = new Map<string, Map<string, { cost: number; tokens: number }>>();

  let totalCostUsd = 0;
  let totalCacheSavingsUsd = 0;
  let totalSpeedPremiumUsd = 0;
  let fastCostUsd = 0;
  let ultrafastCostUsd = 0;
  let catInput = 0;
  let catCacheRead = 0;
  let catCacheWrite = 0;
  let catOutput = 0;
  let catOther = 0;
  let uncachedInputTokens = 0;
  let cachedInputTokens = 0;
  let cacheCreationTokens = 0;
  let outputTokens = 0;
  let reasoningTokens = 0;
  let totalTokens = 0;
  let totalRecords = 0;

  for (const bucket of filteredBuckets) {
    const tokens = bucketTotalTokens(bucket.totals);
    const cost = Number.isFinite(bucket.costUsd) ? bucket.costUsd : 0;
    const savings = Number.isFinite(bucket.cacheSavingsUsd) ? bucket.cacheSavingsUsd : 0;
    const fast = Number.isFinite(bucket.fastCostUsd) ? (bucket.fastCostUsd ?? 0) : 0;
    const ultrafast = Number.isFinite(bucket.ultrafastCostUsd)
      ? (bucket.ultrafastCostUsd ?? 0)
      : 0;
    const premium = Number.isFinite(bucket.speedPremiumUsd)
      ? (bucket.speedPremiumUsd ?? 0)
      : 0;

    totalCostUsd += cost;
    totalCacheSavingsUsd += savings;
    totalSpeedPremiumUsd += premium;
    fastCostUsd += fast;
    ultrafastCostUsd += ultrafast;

    if (bucket.categoryCostUsd) {
      catInput += bucket.categoryCostUsd.input || 0;
      catCacheRead += bucket.categoryCostUsd.cacheRead || 0;
      catCacheWrite += bucket.categoryCostUsd.cacheWrite || 0;
      catOutput += bucket.categoryCostUsd.output || 0;
      const categorized =
        (bucket.categoryCostUsd.input || 0) +
        (bucket.categoryCostUsd.cacheRead || 0) +
        (bucket.categoryCostUsd.cacheWrite || 0) +
        (bucket.categoryCostUsd.output || 0);
      if (cost > categorized + 1e-6) {
        catOther += cost - categorized;
      }
    } else if (cost > 0) {
      catOther += cost;
    }

    uncachedInputTokens += bucket.totals.uncachedInputTokens || 0;
    cachedInputTokens += bucket.totals.cachedInputTokens || 0;
    cacheCreationTokens += bucket.totals.cacheCreationTokens || 0;
    outputTokens += bucket.totals.outputTokens || 0;
    reasoningTokens += bucket.totals.reasoningTokens || 0;
    totalTokens += tokens;
    totalRecords += bucket.records || 0;

    const pEntry = providerMap.get(bucket.provider) ?? {
      costUsd: 0,
      totalTokens: 0,
      records: 0,
      maxBucketSessions: 0,
    };
    pEntry.costUsd += cost;
    pEntry.totalTokens += tokens;
    pEntry.records += bucket.records || 0;
    pEntry.maxBucketSessions = Math.max(pEntry.maxBucketSessions, bucket.sessions || 0);
    providerMap.set(bucket.provider, pEntry);

    const modelKey = `${bucket.provider}\0${bucket.model}`;
    const mEntry = modelMap.get(modelKey) ?? {
      model: bucket.model,
      provider: bucket.provider,
      costUsd: 0,
      totalTokens: 0,
      uncachedInputTokens: 0,
      cachedInputTokens: 0,
      outputTokens: 0,
      cacheSavingsUsd: 0,
      records: 0,
    };
    mEntry.costUsd += cost;
    mEntry.totalTokens += tokens;
    mEntry.uncachedInputTokens += bucket.totals.uncachedInputTokens || 0;
    mEntry.cachedInputTokens += bucket.totals.cachedInputTokens || 0;
    mEntry.outputTokens += bucket.totals.outputTokens || 0;
    mEntry.cacheSavingsUsd += savings;
    mEntry.records += bucket.records || 0;
    modelMap.set(modelKey, mEntry);

    const periodKey = options.hourly && bucket.hourStart ? bucket.hourStart : bucket.day;
    const dEntry = dayMap.get(periodKey) ?? {
      periodKey,
      costUsd: 0,
      totalTokens: 0,
      uncachedInputTokens: 0,
      cachedInputTokens: 0,
      outputTokens: 0,
      cacheSavingsUsd: 0,
      records: 0,
    };
    dEntry.costUsd += cost;
    dEntry.totalTokens += tokens;
    dEntry.uncachedInputTokens += bucket.totals.uncachedInputTokens || 0;
    dEntry.cachedInputTokens += bucket.totals.cachedInputTokens || 0;
    dEntry.outputTokens += bucket.totals.outputTokens || 0;
    dEntry.cacheSavingsUsd += savings;
    dEntry.records += bucket.records || 0;
    dayMap.set(periodKey, dEntry);

    let perProvider = periodProviderMap.get(periodKey);
    if (!perProvider) {
      perProvider = new Map();
      periodProviderMap.set(periodKey, perProvider);
    }
    const slot = perProvider.get(bucket.provider) ?? { cost: 0, tokens: 0 };
    slot.cost += cost;
    slot.tokens += tokens;
    perProvider.set(bucket.provider, slot);
  }

  const providers: T3CodeProviderSummaryRow[] = [...providerMap.entries()]
    .map(([provider, stats]) => ({
      provider,
      costUsd: stats.costUsd,
      totalTokens: stats.totalTokens,
      sessions: sourceSessionsByProvider.get(provider) ?? stats.maxBucketSessions,
      records: stats.records,
      costShare: totalCostUsd > 0 ? stats.costUsd / totalCostUsd : 0,
      tokenShare: totalTokens > 0 ? stats.totalTokens / totalTokens : 0,
    }))
    .sort((a, b) => b.costUsd - a.costUsd || b.totalTokens - a.totalTokens);

  const periodKeys = options.hourly
    ? hourlyChartPeriods(dayMap.keys())
    : (() => {
        const enumerated = enumerateDayRange(summary.sinceDay, summary.untilDay);
        if (enumerated.length > 0) return enumerated;
        return [...dayMap.keys()].sort();
      })();

  const seriesByProvider: Record<string, { cost: number[]; tokens: number[] }> = {};
  for (const row of providers) {
    const costArr: number[] = [];
    const tokArr: number[] = [];
    for (const key of periodKeys) {
      const slot = periodProviderMap.get(key)?.get(row.provider);
      costArr.push(slot?.cost ?? 0);
      tokArr.push(slot?.tokens ?? 0);
    }
    seriesByProvider[row.provider] = { cost: costArr, tokens: tokArr };
  }

  const byModel: T3CodeModelBreakdownRow[] = [...modelMap.values()]
    .map((row) => ({
      ...row,
      costShare: totalCostUsd > 0 ? row.costUsd / totalCostUsd : 0,
      tokenShare: totalTokens > 0 ? row.totalTokens / totalTokens : 0,
    }))
    .sort((a, b) => b.costUsd - a.costUsd || b.totalTokens - a.totalTokens);

  const byDay: T3CodeDayBreakdownRow[] = [...dayMap.values()]
    .map((row) => ({
      ...row,
      costShare: totalCostUsd > 0 ? row.costUsd / totalCostUsd : 0,
      tokenShare: totalTokens > 0 ? row.totalTokens / totalTokens : 0,
    }))
    .sort((a, b) => (a.periodKey < b.periodKey ? 1 : -1));

  const standardCostUsd = Math.max(0, totalCostUsd - fastCostUsd - ultrafastCostUsd);
  const totalSessions =
    totalSourceSessions > 0
      ? totalSourceSessions
      : providers.reduce((sum, item) => sum + item.sessions, 0);

  return {
    totalCostUsd,
    totalCacheSavingsUsd,
    totalSpeedPremiumUsd,
    standardCostUsd,
    fastCostUsd,
    ultrafastCostUsd,
    categoryCost: {
      input: catInput,
      cacheRead: catCacheRead,
      cacheWrite: catCacheWrite,
      output: catOutput,
      other: catOther,
    },
    totals: {
      uncachedInputTokens,
      cachedInputTokens,
      cacheCreationTokens,
      outputTokens,
      reasoningTokens,
      totalTokens,
    },
    totalSessions,
    totalRecords,
    malformedRecords,
    hasRefreshingSources,
    activeProviderFilter,
    availableProviders: [...providersInScope].sort(),
    providers,
    periodKeys,
    seriesByProvider,
    byModel,
    byDay,
    accessRequests: summary.accessRequests ?? [],
  };
}
