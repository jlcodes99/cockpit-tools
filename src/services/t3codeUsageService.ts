import { invoke } from '@tauri-apps/api/core';
import type {
  T3CodeUsageQuery,
  T3CodeUsageRangeDays,
  T3CodeUsageResponse,
} from '../types/t3codeUsage';

const memoryCache = new Map<string, T3CodeUsageResponse>();

function cacheKey(instanceId: string | undefined, rangeDays: T3CodeUsageRangeDays): string {
  return `${instanceId?.trim() || '__default__'}:${rangeDays}`;
}

function localTimeZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
}

function formatDayInZone(date: Date, timeZone: string): string {
  try {
    return new Intl.DateTimeFormat('en-CA', {
      timeZone,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    }).format(date);
  } catch {
    return date.toISOString().slice(0, 10);
  }
}

export function buildT3codeUsageQuery(
  instanceId: string | undefined,
  rangeDays: T3CodeUsageRangeDays,
  options?: { provisional?: boolean; cacheOnly?: boolean },
): T3CodeUsageQuery {
  const timeZone = localTimeZone();
  const now = new Date();
  const untilDay = formatDayInZone(now, timeZone);

  if (rangeDays === 1) {
    const start = new Date(now.getTime() - 24 * 60 * 60 * 1000);
    return {
      instanceId,
      rangeDays,
      timeZone,
      sinceDay: formatDayInZone(start, timeZone),
      untilDay,
      sinceTime: start.toISOString(),
      untilTime: now.toISOString(),
      provisional: options?.provisional ?? false,
      cacheOnly: options?.cacheOnly ?? false,
    };
  }

  const start = new Date(now.getTime() - (rangeDays - 1) * 24 * 60 * 60 * 1000);
  return {
    instanceId,
    rangeDays,
    timeZone,
    sinceDay: formatDayInZone(start, timeZone),
    untilDay,
    provisional: options?.provisional ?? false,
    cacheOnly: options?.cacheOnly ?? false,
  };
}

export function peekT3codeUsageCache(
  instanceId: string | undefined,
  rangeDays: T3CodeUsageRangeDays,
): T3CodeUsageResponse | null {
  return memoryCache.get(cacheKey(instanceId, rangeDays)) ?? null;
}

export async function getT3codeUsageSummary(
  query: T3CodeUsageQuery,
): Promise<T3CodeUsageResponse> {
  const response = await invoke<T3CodeUsageResponse>('get_t3code_usage_summary', { query });
  if (response.summary) {
    memoryCache.set(cacheKey(query.instanceId, query.rangeDays), response);
  }
  return response;
}
