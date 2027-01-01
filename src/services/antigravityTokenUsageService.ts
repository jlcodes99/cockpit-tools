import { invoke } from '@tauri-apps/api/core';
import { useCallback, useEffect, useState } from 'react';
import type {
  AntigravityRehydrateStatus,
  AntigravityTokenUsageSettings,
  AntigravityUsageRangePreset,
  ConversationDetailResponse,
  DashboardBundleResponse,
  DashboardQueryRequest,
  KpiSummary,
  QuotaCalibrationRequest,
  QuotaCalibrationResponse,
} from '../types/antigravityTokenUsage';

export const ANTIGRAVITY_TOKEN_USAGE_RANGE_STORAGE_KEY =
  'agtools.antigravity.token_usage.range.v1';
const RANGE_CHANGED_EVENT = 'agtools:antigravity-token-usage-range-changed';

const queryBundleCache = new Map<string, DashboardBundleResponse>();
const presetSummaryCache = new Map<
  AntigravityUsageRangePreset,
  { calendarKey: string; bundle: DashboardBundleResponse }
>();
let lastSyncedAtMs = 0;
let dataDirRevision = 0;
let snapshotRevision = 0;
let inFlightIncrementalSync: {
  key: string;
  promise: Promise<DashboardBundleResponse>;
} | null = null;

export function normalizeAntigravityUsageRange(
  value: unknown,
): AntigravityUsageRangePreset {
  if (
    value === 'today' ||
    value === '7d' ||
    value === '30d' ||
    value === 'month' ||
    value === 'all'
  ) {
    return value;
  }
  return '30d';
}

export function getSavedAntigravityUsageRange(): AntigravityUsageRangePreset {
  if (typeof window === 'undefined') {
    return '30d';
  }
  try {
    return normalizeAntigravityUsageRange(
      window.localStorage.getItem(ANTIGRAVITY_TOKEN_USAGE_RANGE_STORAGE_KEY),
    );
  } catch {
    return '30d';
  }
}

export function setSavedAntigravityUsageRange(
  next: AntigravityUsageRangePreset,
): void {
  if (typeof window === 'undefined') {
    return;
  }
  const normalized = normalizeAntigravityUsageRange(next);
  try {
    window.localStorage.setItem(
      ANTIGRAVITY_TOKEN_USAGE_RANGE_STORAGE_KEY,
      normalized,
    );
  } catch {
    // Ignore storage write errors in restricted webviews.
  }
  window.dispatchEvent(
    new CustomEvent<AntigravityUsageRangePreset>(RANGE_CHANGED_EVENT, {
      detail: normalized,
    }),
  );
}

export function useAntigravityUsageRange(): [
  AntigravityUsageRangePreset,
  (next: AntigravityUsageRangePreset) => void,
] {
  const [range, setRange] = useState<AntigravityUsageRangePreset>(() =>
    getSavedAntigravityUsageRange(),
  );

  useEffect(() => {
    const handleCustom = (event: Event) => {
      const detail = (event as CustomEvent<AntigravityUsageRangePreset>).detail;
      setRange(normalizeAntigravityUsageRange(detail));
    };
    const handleStorage = (event: StorageEvent) => {
      if (event.key === ANTIGRAVITY_TOKEN_USAGE_RANGE_STORAGE_KEY) {
        setRange(normalizeAntigravityUsageRange(event.newValue));
      }
    };
    window.addEventListener(RANGE_CHANGED_EVENT, handleCustom);
    window.addEventListener('storage', handleStorage);
    return () => {
      window.removeEventListener(RANGE_CHANGED_EVENT, handleCustom);
      window.removeEventListener('storage', handleStorage);
    };
  }, []);

  const updateRange = useCallback((next: AntigravityUsageRangePreset) => {
    const normalized = normalizeAntigravityUsageRange(next);
    setRange(normalized);
    setSavedAntigravityUsageRange(normalized);
  }, []);

  return [range, updateRange];
}

function queryCalendarKey(query: DashboardQueryRequest): string {
  const now = new Date();
  if (query.tzOffsetMinutes != null) {
    const minutes = Math.max(-840, Math.min(840, query.tzOffsetMinutes));
    const date = new Date(now.getTime() + minutes * 60_000).toISOString().slice(0, 10);
    return `fixed:${minutes}:${date}`;
  }
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  return `local:${zone}:${now.getTimezoneOffset()}:${now.toDateString()}`;
}

function buildQueryKey(q: DashboardQueryRequest, calendarKey: string): string {
  return JSON.stringify([
    q.preset ?? '30d',
    q.from ?? '',
    q.to ?? '',
    q.granularity ?? 'day',
    q.model ?? '',
    q.workspace ?? '',
    q.kind ?? '',
    q.search ?? '',
    q.source ?? '',
    q.accountId ?? '',
    q.usagePage ?? null,
    calendarKey,
    q.sort ?? 'lastModifiedTime',
    q.order ?? 'desc',
    q.page ?? 1,
    q.pageSize ?? 20,
  ]);
}

function isUnfilteredPresetQuery(q: DashboardQueryRequest): boolean {
  return (
    !q.from &&
    !q.to &&
    (!q.granularity || q.granularity === 'day') &&
    !q.model &&
    !q.workspace &&
    !q.kind &&
    !q.source &&
    !q.accountId &&
    !q.search
  );
}

// A query can finish building a bundle from the old Rust snapshot after a
// scan has published its replacement, even in the same data directory.
function invalidateUsageSnapshot(): void {
  snapshotRevision++;
  queryBundleCache.clear();
  presetSummaryCache.clear();
  lastSyncedAtMs = Date.now();
}

function recordBundleInCache(
  q: DashboardQueryRequest,
  calendarKey: string,
  bundle: DashboardBundleResponse,
): void {
  const key = buildQueryKey(q, calendarKey);
  // Keep the current and preceding full query for back-navigation. Each
  // response duplicates the workspace, model and time-series aggregates.
  queryBundleCache.delete(key);
  queryBundleCache.set(key, bundle);
  if (queryBundleCache.size > 2) {
    queryBundleCache.delete(queryBundleCache.keys().next().value!);
  }
  if (q.tzOffsetMinutes == null && isUnfilteredPresetQuery(q)) {
    const preset = normalizeAntigravityUsageRange(q.preset);
    presetSummaryCache.set(preset, { calendarKey, bundle });
  }
}

export function peekCachedAntigravityTokenUsage(
  query: DashboardQueryRequest = {},
): DashboardBundleResponse | null {
  return queryBundleCache.get(buildQueryKey(query, queryCalendarKey(query))) ?? null;
}

export function peekCachedAntigravitySummaryByPreset(
  preset: AntigravityUsageRangePreset,
): DashboardBundleResponse | null {
  const entry = presetSummaryCache.get(preset);
  return entry?.calendarKey === queryCalendarKey({}) ? entry.bundle : null;
}

export function hasRecentAntigravityTokenSync(maxAgeMs = 4_000): boolean {
  return lastSyncedAtMs > 0 && Date.now() - lastSyncedAtMs <= maxAgeMs;
}

export function readCachedAntigravityUsageOverview(preset: AntigravityUsageRangePreset): Promise<KpiSummary | null> {
  return invoke('antigravity_read_cached_usage_overview', { preset });
}

export async function queryAntigravityTokenUsage(
  query: DashboardQueryRequest = {},
): Promise<DashboardBundleResponse> {
  const calendarKey = queryCalendarKey(query);
  const revision = snapshotRevision;
  const res = await invoke<DashboardBundleResponse>(
    'antigravity_query_token_usage',
    { query },
  );
  if (revision === snapshotRevision) {
    if (calendarKey !== queryCalendarKey(query)) {
      return queryAntigravityTokenUsage(query);
    }
    recordBundleInCache(query, calendarKey, res);
    if (lastSyncedAtMs === 0) {
      lastSyncedAtMs = Date.now();
    }
  }
  return res;
}

export async function syncAntigravityTokenUsage(
  rebuild = false,
  query: DashboardQueryRequest = {},
): Promise<DashboardBundleResponse> {
  const calendarKey = queryCalendarKey(query);
  const key = buildQueryKey(query, calendarKey);
  const revision = dataDirRevision;

  if (!rebuild && inFlightIncrementalSync) {
    const inflight = inFlightIncrementalSync;
    const shared = await inflight.promise;
    if (inflight.key === key) {
      return shared;
    }
    return await queryAntigravityTokenUsage(query);
  }

  const runPromise = (async () => {
    const res = await invoke<DashboardBundleResponse>(
      'antigravity_sync_token_usage',
      {
        rebuild,
        query,
      },
    );
    if (revision === dataDirRevision) {
      invalidateUsageSnapshot();
      if (calendarKey !== queryCalendarKey(query)) {
        return queryAntigravityTokenUsage(query);
      }
      recordBundleInCache(query, calendarKey, res);
    }
    return res;
  })();

  if (!rebuild) {
    inFlightIncrementalSync = { key, promise: runPromise };
    try {
      return await runPromise;
    } finally {
      if (inFlightIncrementalSync?.promise === runPromise) {
        inFlightIncrementalSync = null;
      }
    }
  }

  return await runPromise;
}

export async function getAntigravityConversationTokenDetail(
  conversationId: string,
): Promise<ConversationDetailResponse> {
  return await invoke('antigravity_get_conversation_token_detail', {
    conversationId,
  });
}

export async function getAntigravityTokenUsageSettings(): Promise<AntigravityTokenUsageSettings> {
  return await invoke('antigravity_get_token_usage_settings');
}

export async function setAntigravityTokenUsageDataDir(
  customDir: string | null,
  query: DashboardQueryRequest = {},
  retainDeleted?: boolean,
): Promise<DashboardBundleResponse> {
  const calendarKey = queryCalendarKey(query);
  const res = await invoke<DashboardBundleResponse>(
    'antigravity_set_token_usage_data_dir',
    {
      customDir,
      retainDeleted,
      query,
    },
  );
  dataDirRevision++;
  inFlightIncrementalSync = null;
  invalidateUsageSnapshot();
  if (calendarKey !== queryCalendarKey(query)) {
    return queryAntigravityTokenUsage(query);
  }
  recordBundleInCache(query, calendarKey, res);
  return res;
}

export async function setAntigravityRehydrateEnabled(
  enabled: boolean,
): Promise<AntigravityRehydrateStatus> {
  const status = await invoke<AntigravityRehydrateStatus>(
    'antigravity_set_rehydrate_enabled',
    { enabled },
  );
  queryBundleCache.forEach((bundle) => {
    if (bundle.settings) {
      bundle.settings.rehydrate = status;
    }
  });
  presetSummaryCache.forEach(({ bundle }) => {
    if (bundle.settings) {
      bundle.settings.rehydrate = status;
    }
  });
  return status;
}

export async function analyzeAntigravityQuotaCapacity(
  request?: QuotaCalibrationRequest,
): Promise<QuotaCalibrationResponse> {
  return await invoke<QuotaCalibrationResponse>(
    'antigravity_analyze_quota_capacity',
    { request },
  );
}
