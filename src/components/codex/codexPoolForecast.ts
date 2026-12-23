import type { QuotaHistoryPoint } from './codexQuotaHistoryChart';
import { getCodexEffectiveQuotaPercentages, getCodexQuotaWindows, type CodexAccount } from '../../types/codex';

export const PERIOD = 15 * 60_000;
export const DAY = 96 * PERIOD;

export function poolWindows(accounts: CodexAccount[], now: number) {
  return accounts.flatMap(account => {
    const until = Date.parse(account.subscription_active_until ?? '');
    if (account.requires_reauth || account.quota_error || until <= now) return [];
    const effective = getCodexEffectiveQuotaPercentages(account.quota);
    return getCodexQuotaWindows(account.quota).flatMap(window => {
      const weekly = window.windowMinutes == null ? window.id === 'secondary' : window.windowMinutes >= 10080;
      const reset = window.resetTime ? window.resetTime * 1000 : null;
      if (reset && reset <= now) return [];
      const quota = account.quota;
      if (!quota) return [];
      const primary = window.id === 'primary';
      const present = primary ? quota.hourly_window_present : quota.weekly_window_present;
      const raw = primary ? quota.hourly_percentage : quota.weekly_percentage;
      if (present === false || !Number.isFinite(raw) || raw < 0 || raw > 100) return [];
      const remaining = window.id === 'primary' ? effective.hourly : effective.weekly;
      if (remaining == null) return [];
      if (!Number.isFinite(remaining) || remaining < 0 || remaining > 100) return [];
      const floor = weekly && reset && reset - now <= 7 * DAY && window.windowMinutes === 10080
        ? Math.floor((reset - now) / DAY) * 100 / 7 : null;
      const blocked = primary && effective.weeklyBlocksHourly;
      return [{ account, weekly, remaining, reset, floor, until,
        repeats: window.windowMinutes === 10080, blocked, expiresFirst: !!reset && until <= reset }];
    });
  });
}

// A flat pool total is meaningful only when the same members contributed.
// Keep gaps instead of treating a missing sample as an empty account.
export function poolSeries(samples: QuotaHistoryPoint[][], weekly: boolean, from: number) {
  const totals = Array<number>(96).fill(0);
  const counts = Array<number>(96).fill(0);
  for (const points of samples) {
    let last = -1;
    for (const point of points) {
      const index = Math.floor((point.bucketStart - from) / PERIOD);
      if (index < 0 || index >= totals.length || index === last) continue;
      last = index;
      const value = weekly ? point.weeklyRemaining : point.shortRemaining;
      if (value == null) continue;
      totals[index] += value;
      counts[index]++;
    }
  }
  return totals.map((value, i) => samples.length && counts[i] === samples.length ? value : null);
}

type PoolRow = ReturnType<typeof poolWindows>[number];

// Project only a reported reset. Repeat it only for explicit seven-day windows.
export function poolTimeline(row: PoolRow, now: number, horizon: number) {
  const end = Math.min(now + horizon, Number.isFinite(row.until) ? row.until : Infinity);
  const segments = [];
  let start = now;
  let next = row.blocked ? null : row.reset;
  while (start < end) {
    const stop = Math.min(next ?? Infinity, end);
    segments.push({ start, stop, value: start === now ? row.remaining : 100 });
    if (!next || !row.repeats) {
      if (stop < end) segments.push({ start: stop, stop: end, value: 100 });
      break;
    }
    start = stop;
    next += 7 * DAY;
  }
  return segments;
}
