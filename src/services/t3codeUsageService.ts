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
    const parts = new Intl.DateTimeFormat('en-CA', {
      timeZone,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    }).formatToParts(date);
    const year = parts.find((part) => part.type === 'year');
    const month = parts.find((part) => part.type === 'month');
    const day = parts.find((part) => part.type === 'day');
    if (year && month && day) {
      return `${year.value}-${month.value}-${day.value}`;
    }
  } catch {
    // Fall back to the UTC date if the host cannot format the requested zone.
  }
  return date.toISOString().slice(0, 10);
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

  // Do calendar arithmetic on the local date without resolving a local time.
  const startDay = new Date(`${untilDay}T00:00:00Z`);
  startDay.setUTCDate(startDay.getUTCDate() - (rangeDays - 1));
  return {
    instanceId,
    rangeDays,
    timeZone,
    sinceDay: startDay.toISOString().slice(0, 10),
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
    // Keep enough snapshots for the four range switches, independent of
    // how many profiles were opened. Older queries can use the disk cache.
    const key = cacheKey(query.instanceId, query.rangeDays);
    memoryCache.delete(key);
    memoryCache.set(key, response);
    if (memoryCache.size > 4) memoryCache.delete(memoryCache.keys().next().value!);
  }
  return response;
}
