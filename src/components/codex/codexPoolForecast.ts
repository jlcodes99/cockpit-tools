import type { QuotaHistoryPoint } from './codexQuotaHistoryChart';
import { getCodexEffectiveQuotaPercentages, getCodexQuotaWindows, parseCodexSubscriptionDate, type CodexAccount } from '../../types/codex';

export const PERIOD = 15 * 60_000;
export const DAY = 96 * PERIOD;

// Keep the same instant under the cursor or pinch centre while changing scale.
export function poolViewport(view: { offset: number; span: number }, factor: number,
  anchor: number, target: number, minimum: number) {
  const span = Math.min(1, Math.max(minimum, view.span * factor));
  const offset = Math.max(0, Math.min(1 - span, view.offset + anchor * view.span - target * span));
  return { offset, span };
}

export function poolWindows(accounts: CodexAccount[], now: number) {
  return accounts.flatMap(account => {
    const until = parseCodexSubscriptionDate(account.subscription_active_until)?.getTime() ?? Infinity;
    if (account.requires_reauth || account.quota_error || until <= now) return [];
    const effective = getCodexEffectiveQuotaPercentages(account.quota);
    const windows = getCodexQuotaWindows(account.quota).flatMap(window => {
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
    // Mirror the history writer when a plan reports two windows of the same
    // kind. One account must not contribute the same history twice.
    if (windows.length === 2 && windows[0].weekly === windows[1].weekly) {
      return [windows[0].weekly ? windows[1] : windows[0]];
    }
    return windows;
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
      totals[index] += !weekly && point.weeklyRemaining === 0 ? 0 : value;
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

export function poolTotals(rows: PoolRow[]) {
  const total = rows.reduce((sum, row) => sum + row.remaining, 0);
  const floor = rows.length > 0 && rows.every(row => row.floor != null && !row.expiresFirst)
    ? rows.reduce((sum, row) => sum + row.floor!, 0) : null;
  return { total, maximum: rows.length * 100, floor,
    spendable: floor == null ? null : Math.max(0, total - floor) };
}

// Only draw the reserve for the known current seven-day cycle. Older samples
// contain no reset timestamps, so a previous cycle cannot be reconstructed.
export function poolReserveSeries(rows: PoolRow[], from: number): (number | null)[] {
  return Array.from({ length: DAY / PERIOD }, (_, i) => {
    const time = from + i * PERIOD;
    let reserve = 0;
    for (const row of rows) {
      if (!row.repeats || !row.reset || row.expiresFirst
          || row.reset <= time || row.reset - time > 7 * DAY) return null;
      reserve += Math.floor((row.reset - time) / DAY) * 100 / 7;
    }
    return rows.length ? reserve : null;
  });
}

export type PoolStep = { at: number; value: number };

// Short windows contribute the remaining balance until their next known
// reset. Weekly capacity is the daily equivalent of a confirmed seven-day
// allowance, with expired subscriptions removed at their end time.
export function poolSteps(rows: PoolRow[], weekly: boolean, now: number, horizon: number): PoolStep[] {
  if (!rows.length || (weekly && rows.some(row => !row.repeats))) return [];
  const changes = new Map<number, number>();
  const change = (at: number, amount: number) => {
    if (amount && at > now && at < now + horizon) {
      changes.set(at, (changes.get(at) ?? 0) + amount);
    }
  };
  let total = 0;
  for (const row of rows) {
    const balance = weekly ? 100 : row.remaining;
    total += balance;
    const credit = !weekly && row.reset && !row.expiresFirst && !row.blocked
      ? 100 - balance : 0;
    if (row.reset) change(row.reset, credit);
    if (Number.isFinite(row.until)) change(row.until, -(balance + credit));
  }
  const points = [{ at: now, value: total / (weekly ? 7 : 1) }];
  for (const [at, delta] of [...changes].sort(([a], [b]) => a - b)) {
    if (!delta) continue;
    total += delta;
    points.push({ at, value: total / (weekly ? 7 : 1) });
  }
  return points;
}
