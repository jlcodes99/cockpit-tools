import type { Account } from '../types/account';
import {
  getCodexAdditionalQuotaWindows,
  getCodexCodeReviewQuotaMetric,
  getCodexMonthlyCreditUsage,
  getCodexQuotaWindows,
  type CodexAccount,
} from '../types/codex';
import { isRetiredArgonSummaryWindow } from './antigravityModels';

export const DEFAULT_STATIC_COUNTDOWN_INTERVAL_MS = 30_000;
const MAX_SETTIMEOUT_DELAY_MS = 2_147_483_647;
const EXPIRY_BOUNDARY_BUFFER_MS = 250;

/**
 * Normalizes a persisted reset timestamp (RFC 3339 / ISO string, Unix seconds,
 * or Unix milliseconds) to finite epoch milliseconds.
 */
export function parseStaticCountdownTargetMs(
  value: string | number | null | undefined,
): number | null {
  if (typeof value === 'number') {
    if (!Number.isFinite(value) || value <= 0) {
      return null;
    }
    return value > 1_000_000_000_000 ? value : value * 1000;
  }
  if (typeof value === 'string') {
    const trimmed = value.trim();
    if (!trimmed) {
      return null;
    }
    const parsed = Date.parse(trimmed);
    return Number.isFinite(parsed) ? parsed : null;
  }
  return null;
}

/**
 * Returns the earliest finite target strictly in the future relative to `nowMs`.
 */
export function getEarliestUpcomingTargetMs(
  targetsMs: ReadonlyArray<number | null | undefined>,
  nowMs = Date.now(),
): number | null {
  let earliest: number | null = null;
  for (const target of targetsMs) {
    if (typeof target !== 'number' || !Number.isFinite(target) || target <= nowMs) {
      continue;
    }
    if (earliest === null || target < earliest) {
      earliest = target;
    }
  }
  return earliest;
}

/**
 * Computes the next local timer delay to advance countdown text without polling
 * external APIs. When the earliest target expires within `maxIntervalMs`, wakes
 * just after expiry so the UI flips immediately to the reset state.
 */
export function getNextStaticCountdownDelayMs(
  targetsMs: ReadonlyArray<number | null | undefined>,
  nowMs = Date.now(),
  maxIntervalMs = DEFAULT_STATIC_COUNTDOWN_INTERVAL_MS,
): number | null {
  const earliest = getEarliestUpcomingTargetMs(targetsMs, nowMs);
  if (earliest === null) {
    return null;
  }
  const remainingMs = earliest - nowMs;
  if (remainingMs <= maxIntervalMs) {
    return Math.min(
      Math.max(remainingMs + EXPIRY_BOUNDARY_BUFFER_MS, EXPIRY_BOUNDARY_BUFFER_MS),
      MAX_SETTIMEOUT_DELAY_MS,
    );
  }
  return Math.min(
    Math.max(maxIntervalMs, EXPIRY_BOUNDARY_BUFFER_MS),
    MAX_SETTIMEOUT_DELAY_MS,
  );
}

/**
 * Schedules a single local timer tick for the nearest upcoming countdown target.
 * Returns a cleanup callback, or `undefined` if no future target remains.
 */
export function scheduleStaticCountdownTick(
  targetsMs: ReadonlyArray<number | null | undefined>,
  onTick: () => void,
  options?: { nowMs?: number; maxIntervalMs?: number },
): (() => void) | undefined {
  const nowMs = options?.nowMs ?? Date.now();
  const maxIntervalMs = options?.maxIntervalMs ?? DEFAULT_STATIC_COUNTDOWN_INTERVAL_MS;
  const delayMs = getNextStaticCountdownDelayMs(targetsMs, nowMs, maxIntervalMs);
  if (delayMs === null) {
    return undefined;
  }
  const timer = globalThis.setTimeout(onTick, delayMs);
  return () => {
    globalThis.clearTimeout(timer);
  };
}

/**
 * Collects persisted reset timestamps for Antigravity accounts, intentionally
 * including stale cached quotas so offline countdown text still counts down
 * locally to its recorded expiry without fabricating restored quota values.
 */
export function collectAntigravityResetTargetMs(
  accounts: ReadonlyArray<Pick<Account, 'quota'> | null | undefined>,
): number[] {
  const targets: number[] = [];
  for (const account of accounts) {
    const quota = account?.quota;
    if (!quota) {
      continue;
    }
    for (const model of quota.models ?? []) {
      if (isRetiredArgonSummaryWindow(model.name)) {
        continue;
      }
      const parsed = parseStaticCountdownTargetMs(model.reset_time);
      if (parsed !== null) {
        targets.push(parsed);
      }
    }
    for (const group of quota.quota_summary_groups ?? []) {
      for (const win of group.windows ?? []) {
        if (isRetiredArgonSummaryWindow(win.id)) {
          continue;
        }
        const parsed = parseStaticCountdownTargetMs(win.reset_time);
        if (parsed !== null) {
          targets.push(parsed);
        }
      }
    }
  }
  return targets;
}

/**
 * Collects persisted reset timestamps across Codex primary/secondary, additional,
 * monthly credit, and code review quota windows.
 */
export function collectCodexResetTargetMs(
  accounts: ReadonlyArray<CodexAccount | null | undefined>,
): number[] {
  const targets: number[] = [];
  for (const account of accounts) {
    const quota = account?.quota;
    if (!quota) {
      continue;
    }
    for (const win of getCodexQuotaWindows(quota)) {
      const parsed = parseStaticCountdownTargetMs(win.resetTime);
      if (parsed !== null) {
        targets.push(parsed);
      }
    }
    for (const win of getCodexAdditionalQuotaWindows(quota)) {
      const parsed = parseStaticCountdownTargetMs(win.resetTime);
      if (parsed !== null) {
        targets.push(parsed);
      }
    }
    const monthlyCredits = getCodexMonthlyCreditUsage(quota);
    if (monthlyCredits) {
      const parsed = parseStaticCountdownTargetMs(monthlyCredits.resetTime);
      if (parsed !== null) {
        targets.push(parsed);
      }
    }
    const codeReview = getCodexCodeReviewQuotaMetric(quota);
    if (codeReview) {
      const parsed = parseStaticCountdownTargetMs(codeReview.resetTime);
      if (parsed !== null) {
        targets.push(parsed);
      }
    }
  }
  return targets;
}
