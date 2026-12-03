import type { Account, QuotaData, QuotaSummaryGroup, QuotaSummaryWindow } from '../types/account';
import {
  canonicalSummaryWindowKey,
  isRetiredArgonSummaryWindow,
  resolveSummaryWindowPeriod,
} from './antigravityModels';

type WindowPeriod = '5h' | 'weekly' | 'other';

interface FamilyWeeklyState {
  activeExhausted: boolean;
  expiredAndRestored: boolean;
}

function parseResetTimeMs(resetTime?: string | null): number | null {
  const trimmed = resetTime?.trim();
  if (!trimmed) {
    return null;
  }
  const parsed = Date.parse(trimmed);
  return Number.isFinite(parsed) ? parsed : null;
}

function isExpiredReset(resetTime: string | undefined | null, nowMs: number): boolean {
  const resetMs = parseResetTimeMs(resetTime);
  return resetMs !== null && resetMs <= nowMs;
}

function normalizeFamilyKey(raw: string): string {
  const normalized = raw.trim().toLowerCase();
  if (normalized === '3p' || normalized === 'claude') {
    return 'claude';
  }
  if (
    normalized === 'gemini-carbon-wtu' ||
    normalized === 'gemini-carbon' ||
    normalized === 'carbon'
  ) {
    return 'carbon';
  }
  return normalized;
}

function resolveWindowPeriod(id: string, rawPeriod?: string | null): WindowPeriod {
  const period = resolveSummaryWindowPeriod(id, rawPeriod);
  if (period === 'weekly') return 'weekly';
  if (period === '5h') return '5h';
  return 'other';
}

function summaryFamilyForWindow(rawId: string, period: WindowPeriod): string {
  if (period === '5h' || period === 'weekly') {
    const canonical = canonicalSummaryWindowKey(rawId.trim(), period);
    const colonIndex = canonical.indexOf(':');
    if (colonIndex > 0) {
      return normalizeFamilyKey(canonical.slice(0, colonIndex));
    }
  }
  return normalizeFamilyKey(rawId.replace(/[:-]+$/, ''));
}

function classifySummaryBucket(rawId: string): { family: string; period: WindowPeriod } | null {
  const trimmed = rawId.trim();
  const lower = trimmed.toLowerCase();
  if (!lower || isRetiredArgonSummaryWindow(lower)) {
    return null;
  }
  const period = resolveWindowPeriod(lower, '');
  if (period === 'other') {
    return null;
  }
  const prefix = lower.slice(0, lower.length - period.length).replace(/[:-]+$/, '');
  if (!prefix) {
    return null;
  }
  return {
    family: summaryFamilyForWindow(trimmed, period),
    period,
  };
}

function modelFamilyForWeeklyGating(rawName: string): string | null {
  const lower = rawName.trim().toLowerCase();
  if (!lower || isRetiredArgonSummaryWindow(lower) || lower.includes('argon')) {
    return null;
  }
  if (lower.includes('carbon')) {
    return 'carbon';
  }
  if (lower.includes('claude') || lower.includes('gpt') || lower.startsWith('3p')) {
    return 'claude';
  }
  if (lower.includes('gemini')) {
    return 'gemini';
  }
  return null;
}

function pickEffectiveReset(primary?: string | null, fallback?: string | null): string {
  if (primary?.trim()) {
    return primary;
  }
  return fallback?.trim() ? fallback : '';
}

function recordWeeklyObservation(
  state: FamilyWeeklyState,
  percentage: number,
  summaryExhausted: boolean | undefined,
  resetTime: string,
  nowMs: number,
): void {
  if (isExpiredReset(resetTime, nowMs)) {
    state.expiredAndRestored = true;
  } else if (percentage <= 0 || summaryExhausted === true) {
    state.activeExhausted = true;
  }
}

function applyBucketReset<
  T extends { percentage: number; summary_exhausted?: boolean },
>(
  item: T,
  resetTime: string,
  period: WindowPeriod,
  weeklyState: FamilyWeeklyState,
  nowMs: number,
): T {
  const expired = isExpiredReset(resetTime, nowMs);
  if (period === 'weekly') {
    if (expired) {
      return { ...item, percentage: 100, summary_exhausted: false };
    }
    return item;
  }

  if (weeklyState.activeExhausted) {
    if (expired) {
      return { ...item, percentage: 0, summary_exhausted: true };
    }
    return item;
  }

  const unblockedByWeeklyReset =
    weeklyState.expiredAndRestored &&
    parseResetTimeMs(resetTime) === null &&
    (item.percentage <= 0 || item.summary_exhausted === true);

  if (expired || unblockedByWeeklyReset) {
    return { ...item, percentage: 100, summary_exhausted: false };
  }
  return item;
}

/**
 * Computes an in-memory quota view with expired `reset_time` windows locally restored
 * without issuing server requests, while keeping 5h resets blocked under an active
 * exhausted weekly cap and leaving disabled or forbidden quotas untouched.
 */
export function resolveEffectiveAntigravityQuota(
  quota?: QuotaData | null,
  nowMs = Date.now(),
  accountDisabled = false,
): QuotaData | undefined {
  if (!quota) {
    return undefined;
  }
  if (accountDisabled || quota.is_forbidden || quota.quota_data_stale) {
    return quota;
  }

  const modelResets = new Map<string, string>();
  for (const model of quota.models ?? []) {
    if (model.reset_time?.trim()) {
      const lower = model.name.trim().toLowerCase();
      if (!modelResets.has(lower)) {
        modelResets.set(lower, model.reset_time);
      }
    }
  }

  const summaryWindowMeta = new Map<
    string,
    { family: string; period: WindowPeriod; resetTime: string }
  >();
  const weeklyStates = new Map<string, FamilyWeeklyState>();
  const getWeeklyState = (family: string): FamilyWeeklyState => {
    let state = weeklyStates.get(family);
    if (!state) {
      state = { activeExhausted: false, expiredAndRestored: false };
      weeklyStates.set(family, state);
    }
    return state;
  };

  for (const group of quota.quota_summary_groups ?? []) {
    for (const win of group.windows ?? []) {
      if (isRetiredArgonSummaryWindow(win.id)) {
        continue;
      }
      const lowerId = win.id.trim().toLowerCase();
      const period = resolveWindowPeriod(win.id, win.period);
      const family = summaryFamilyForWindow(win.id, period);
      const resetTime = pickEffectiveReset(win.reset_time, modelResets.get(lowerId));
      if (period === 'weekly') {
        recordWeeklyObservation(
          getWeeklyState(family),
          win.percentage,
          win.summary_exhausted,
          resetTime,
          nowMs,
        );
      }
      summaryWindowMeta.set(lowerId, { family, period, resetTime });
    }
  }

  for (const model of quota.models ?? []) {
    const lowerId = model.name.trim().toLowerCase();
    const meta = summaryWindowMeta.get(lowerId);
    const classified = meta
      ? { family: meta.family, period: meta.period, windowReset: meta.resetTime }
      : (() => {
          const bucket = classifySummaryBucket(model.name);
          return bucket ? { ...bucket, windowReset: '' } : null;
        })();
    if (!classified || classified.period !== 'weekly') {
      continue;
    }
    const resetTime = pickEffectiveReset(model.reset_time, classified.windowReset);
    recordWeeklyObservation(
      getWeeklyState(classified.family),
      model.percentage,
      model.summary_exhausted,
      resetTime,
      nowMs,
    );
  }

  const nextSummaryGroups: QuotaSummaryGroup[] | undefined = quota.quota_summary_groups?.map(
    (group) => ({
      ...group,
      windows: (group.windows ?? []).map((win): QuotaSummaryWindow => {
        if (isRetiredArgonSummaryWindow(win.id)) {
          return win;
        }
        const lowerId = win.id.trim().toLowerCase();
        const period = resolveWindowPeriod(win.id, win.period);
        const family = summaryFamilyForWindow(win.id, period);
        const resetTime = pickEffectiveReset(win.reset_time, modelResets.get(lowerId));
        const weeklyState = weeklyStates.get(family) ?? {
          activeExhausted: false,
          expiredAndRestored: false,
        };
        return applyBucketReset(win, resetTime, period, weeklyState, nowMs);
      }),
    }),
  );

  const nextModels = (quota.models ?? []).map((model) => {
    if (isRetiredArgonSummaryWindow(model.name)) {
      return model;
    }
    const lowerId = model.name.trim().toLowerCase();
    const meta = summaryWindowMeta.get(lowerId);
    const classified = meta
      ? { family: meta.family, period: meta.period, windowReset: meta.resetTime }
      : (() => {
          const bucket = classifySummaryBucket(model.name);
          return bucket ? { ...bucket, windowReset: '' } : null;
        })();
    if (classified) {
      const weeklyState = weeklyStates.get(classified.family) ?? {
        activeExhausted: false,
        expiredAndRestored: false,
      };
      const resetTime = pickEffectiveReset(model.reset_time, classified.windowReset);
      return applyBucketReset(model, resetTime, classified.period, weeklyState, nowMs);
    }

    if (isExpiredReset(model.reset_time, nowMs)) {
      const family = modelFamilyForWeeklyGating(model.name);
      const blockedByWeekly = family ? (weeklyStates.get(family)?.activeExhausted ?? false) : false;
      if (blockedByWeekly) {
        return { ...model, percentage: 0, summary_exhausted: true };
      }
      return { ...model, percentage: 100, summary_exhausted: false };
    }

    return model;
  });

  return {
    ...quota,
    models: nextModels,
    ...(nextSummaryGroups ? { quota_summary_groups: nextSummaryGroups } : {}),
  };
}

const MAX_SETTIMEOUT_DELAY_MS = 2_147_483_647;
const RESET_BOUNDARY_BUFFER_MS = 250;

/**
 * Finds the earliest upcoming `reset_time` timestamp (> `nowMs`) across active,
 * non-forbidden, non-stale Antigravity accounts so UI views can schedule one wake-up
 * at the next reset boundary without polling.
 */
export function getEarliestUpcomingAntigravityResetMs(
  accounts: ReadonlyArray<Pick<Account, 'disabled' | 'quota'>>,
  nowMs = Date.now(),
): number | null {
  let earliest: number | null = null;
  const considerReset = (resetTime?: string | null) => {
    const resetMs = parseResetTimeMs(resetTime);
    if (resetMs === null || resetMs <= nowMs) {
      return;
    }
    if (earliest === null || resetMs < earliest) {
      earliest = resetMs;
    }
  };

  for (const account of accounts) {
    if (account.disabled || !account.quota || account.quota.is_forbidden || account.quota.quota_data_stale) {
      continue;
    }
    for (const model of account.quota.models ?? []) {
      if (isRetiredArgonSummaryWindow(model.name)) {
        continue;
      }
      considerReset(model.reset_time);
    }
    for (const group of account.quota.quota_summary_groups ?? []) {
      for (const win of group.windows ?? []) {
        if (isRetiredArgonSummaryWindow(win.id)) {
          continue;
        }
        considerReset(win.reset_time);
      }
    }
  }

  return earliest;
}

/**
 * Schedules a single timeout just after the next upcoming Antigravity `reset_time`
 * across `accounts`, returning a cleanup callback for `useEffect`.
 */
export function scheduleNextAntigravityQuotaReset(
  accounts: ReadonlyArray<Pick<Account, 'disabled' | 'quota'>>,
  onElapsed: () => void,
  nowMs = Date.now(),
): (() => void) | undefined {
  const nextResetMs = getEarliestUpcomingAntigravityResetMs(accounts, nowMs);
  if (nextResetMs === null) {
    return undefined;
  }
  const delayMs = Math.min(
    Math.max(nextResetMs - nowMs + RESET_BOUNDARY_BUFFER_MS, RESET_BOUNDARY_BUFFER_MS),
    MAX_SETTIMEOUT_DELAY_MS,
  );
  const timer = globalThis.setTimeout(onElapsed, delayMs);
  return () => {
    globalThis.clearTimeout(timer);
  };
}
