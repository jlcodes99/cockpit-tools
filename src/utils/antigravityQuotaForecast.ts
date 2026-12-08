import type { Account, QuotaSummaryWindow } from '../types/account';
import type { QuotaCalibrationResponse } from '../types/antigravityTokenUsage';
import { isGcpTosAccount, resolveAntigravityTierBadge } from './account';
import { canonicalSummaryWindowKey, resolveSummaryWindowPeriod } from './antigravityModels';

const DAY_COUNT = 14;
const MAX_QUOTA_AGE_MS = 5 * 60 * 60 * 1000;
const MIN_SHARED_SAMPLE_TOKENS = 500_000;
const TOKEN_EPSILON = 0.0001;
const REFERENCE_MODEL = 'gemini-4-hydrogen';

type WindowKind = 'weekly' | 'short';
type Coverage = 'covered' | 'gap' | 'unknown';

interface QuotaWindow {
  fraction: number | null;
  resetAt: number | null;
}

interface BudgetWindow {
  remaining: number;
  resetAt: number | null;
}

interface Budget {
  weekly: BudgetWindow;
  short: BudgetWindow;
}

interface Reset {
  accountId: string;
  kind: WindowKind;
  at: number;
}

interface ForecastPeriod {
  from: number;
  to: number;
  expected: number | null;
  covered: number | null;
  status: Coverage;
}

export interface ForecastDay extends ForecastPeriod {
  resets: Reset[];
  contributions: Map<string, number>;
  slots: ForecastPeriod[];
}

function localTime(anchor: Date, dayOffset: number, hour = 0) {
  return new Date(anchor.getFullYear(), anchor.getMonth(), anchor.getDate() + dayOffset, hour).getTime();
}

export function nextForecastMidnight(now: number) {
  return localTime(new Date(now), 1);
}

export function quotaForecastHistoryRange(now: number) {
  const anchor = new Date(now);
  // Calibration includes both endpoints. Leave the partial current day out.
  return { sinceMs: localTime(anchor, -DAY_COUNT), untilMs: localTime(anchor, 0) - 1 };
}

function estimateFromHistory(data: QuotaCalibrationResponse, now: number) {
  const window = data.customWindow;
  const range = quotaForecastHistoryRange(now);
  if (data.resolvedTier !== 'pro' || data.attributionMode !== 'attributed'
    || !data.hasQuotaHistory || !window?.mixIsObserved
    || window.startMs !== range.sinceMs || window.endMs !== range.untilMs
    || window.weeklyDrop < 10 || window.h5Drop < 15) return null;

  // Carbon has a separate weekly pool. Other Gemini models in the shared
  // pool use both windows, matching the account-window cost calculation.
  const sharedModels = window.byModel.filter((model) => {
    const id = model.modelId.trim().toLowerCase();
    return id.startsWith('gemini-') && !id.includes('carbon');
  });
  if (sharedModels.reduce((sum, model) => sum + model.totalTokens, 0) < MIN_SHARED_SAMPLE_TOKENS) return null;
  const sharedSpend = sharedModels.reduce((sum, model) => sum + model.costUsd, 0);
  const blendedRate = window.modelCapacities.find((model) => model.modelId === REFERENCE_MODEL)?.blendedUsdPerMillion;
  if (!Number.isFinite(sharedSpend) || sharedSpend <= 0 || !blendedRate
    || !Number.isFinite(blendedRate) || blendedRate <= 0) return null;
  const equivalentTokens = sharedSpend / blendedRate * 1_000_000;
  if (!Number.isFinite(equivalentTokens)) return null;
  return {
    daily: equivalentTokens / DAY_COUNT,
    weekly: equivalentTokens * 100 / window.weeklyDrop,
    short: equivalentTokens * 100 / window.h5Drop,
  };
}

function readWindow(reading: Pick<QuotaSummaryWindow, 'percentage' | 'reset_time' | 'summary_exhausted'> | undefined, now: number): QuotaWindow {
  const reset = Date.parse(reading?.reset_time ?? '');
  // An already elapsed timestamp does not confirm a fresh observation.
  if (!reading || (Number.isFinite(reset) && reset <= now)) return { fraction: null, resetAt: null };
  const value = reading.summary_exhausted ? 0 : reading.percentage;
  return {
    fraction: Number.isFinite(value) && value >= 0 && value <= 100 ? value / 100 : null,
    resetAt: Number.isFinite(reset) ? reset : null,
  };
}

function readAccountWindows(account: Account, now: number) {
  const { quota } = account;
  if (!quota || quota.quota_data_stale || quota.quota_summary_stale || account.quota_error) return null;
  const observedAt = (quota.quota_summary_updated_at ?? quota.last_updated) * 1000;
  if (!Number.isFinite(observedAt) || observedAt > now || observedAt < now - MAX_QUOTA_AGE_MS) return null;

  const summaries = quota.quota_summary_groups?.flatMap((group) => group.windows) ?? [];
  const keyFor = (id: string, period?: string) => {
    const normalized = id.trim().toLowerCase();
    return canonicalSummaryWindowKey(normalized, resolveSummaryWindowPeriod(normalized, period));
  };
  const find = (period: 'weekly' | '5h') => {
    const key = `gemini:${period}`;
    return summaries.find((window) => keyFor(window.id, window.period) === key)
      ?? quota.models.find((model) => keyFor(model.name) === key);
  };
  return {
    weekly: readWindow(find('weekly'), now),
    short: readWindow(find('5h'), now),
    // The reading is still valid at the five-hour cutoff.
    expiresAt: Math.floor(observedAt + MAX_QUOTA_AGE_MS) + 1,
  };
}

function nextBindingReset(budget: Budget) {
  const weekly = budget.weekly.resetAt ?? Infinity;
  const short = budget.short.resetAt ?? Infinity;
  if (budget.weekly.remaining === budget.short.remaining) return Math.min(weekly, short);
  return budget.weekly.remaining < budget.short.remaining ? weekly : short;
}

function allocate(budgets: Map<string, Budget>, demand: number, contributions: Map<string, number>) {
  let missing = demand;
  const ordered = [...budgets].sort(([leftId, left], [rightId, right]) =>
    nextBindingReset(left) - nextBindingReset(right) || leftId.localeCompare(rightId));
  for (const [id, budget] of ordered) {
    const tokens = Math.min(missing, budget.weekly.remaining, budget.short.remaining);
    if (tokens <= 0) continue;
    budget.weekly.remaining -= tokens;
    budget.short.remaining -= tokens;
    contributions.set(id, (contributions.get(id) ?? 0) + tokens);
    missing -= tokens;
    if (missing <= TOKEN_EPSILON) break;
  }
  return missing;
}

export function buildAntigravityQuotaForecast(
  data: QuotaCalibrationResponse,
  accounts: readonly Account[],
  now: number,
) {
  const scopedIds = new Set(data.accounts.filter((account) => account.inScope).map((account) => account.accountId));
  const tierBadges = new Map(accounts.map((account) => [
    account.id, resolveAntigravityTierBadge(account.quota),
  ]));
  const proIds = new Set(accounts.filter((account) => tierBadges.get(account.id)?.label === 'PRO'
    && !isGcpTosAccount(account)).map((account) => account.id));
  const confirmedScope = scopedIds.size > 0 && [...scopedIds].every((id) => proIds.has(id));
  const estimate = confirmedScope ? estimateFromHistory(data, now) : null;
  const budgets = new Map<string, Budget>();
  const resets: Reset[] = [];
  let confirmedAccounts = 0;
  let unconfirmedAccounts = false;
  let unknownResets = false;
  let nextRefreshAt = nextForecastMidnight(now);

  for (const account of accounts) {
    if (account.disabled || account.pending_oauth || account.quota?.is_forbidden) continue;
    const tier = tierBadges.get(account.id);
    if (!proIds.has(account.id)) {
      if (tier?.tier === 'UNKNOWN' && scopedIds.has(account.id)) unconfirmedAccounts = true;
      continue;
    }
    const windows = readAccountWindows(account, now);
    if (windows) nextRefreshAt = Math.min(nextRefreshAt, windows.expiresAt);
    for (const kind of ['weekly', 'short'] as const) {
      const at = windows?.[kind].resetAt;
      if (at != null) resets.push({ accountId: account.id, kind, at });
    }
    if (!windows || windows.weekly.fraction === null || windows.short.fraction === null) {
      unconfirmedAccounts = true;
      continue;
    }
    confirmedAccounts++;
    if (windows.weekly.resetAt === null || windows.short.resetAt === null) unknownResets = true;
    if (estimate) {
      budgets.set(account.id, {
        weekly: { remaining: windows.weekly.fraction * estimate.weekly, resetAt: windows.weekly.resetAt },
        short: { remaining: windows.short.fraction * estimate.short, resetAt: windows.short.resetAt },
      });
    }
  }
  resets.sort((left, right) => left.at - right.at);
  let resetIndex = 0;
  let laterQuotaUnknown = unknownResets || unconfirmedAccounts;
  const anchor = new Date(now);

  const days = Array.from({ length: DAY_COUNT }, (_, dayOffset): ForecastDay => {
    const from = localTime(anchor, dayOffset);
    const to = localTime(anchor, dayOffset + 1);
    const stopTimes = dayOffset === 0 ? [5, 10, 15, 20, 24].map((hour) => localTime(anchor, 0, hour)) : [to];
    const dayResets: Reset[] = [];
    const contributions = new Map<string, number>();
    const slots: ForecastPeriod[] = [];
    let start = Math.max(now, from);
    let confirmedGap = false;

    for (const stop of stopTimes) {
      if (stop <= start) continue;
      let cursor = start;
      let missing = 0;
      let slotGap = false;
      const demandUntil = (end: number) => (estimate?.daily ?? 0) * (end - cursor) / (to - from);
      const spendUntil = (end: number) => {
        const unmet = allocate(budgets, demandUntil(end), contributions);
        missing += unmet;
        if (unmet > TOKEN_EPSILON && !laterQuotaUnknown) slotGap = true;
        cursor = end;
      };

      while (resetIndex < resets.length && resets[resetIndex].at < stop) {
        const reset = resets[resetIndex++];
        if (reset.at > cursor) spendUntil(reset.at);
        const budget = budgets.get(reset.accountId);
        if (budget && estimate) {
          budget[reset.kind] = { remaining: estimate[reset.kind], resetAt: null };
        }
        // This refill is known. Another refill for the same window is not.
        laterQuotaUnknown = true;
        dayResets.push(reset);
      }
      spendUntil(stop);

      const expected = estimate ? estimate.daily * (stop - start) / (to - from) : null;
      const covered = expected !== null && budgets.size ? Math.max(0, expected - missing) : null;
      slots.push({
        from: start, to: stop, expected, covered,
        status: covered === null ? 'unknown' : missing <= TOKEN_EPSILON ? 'covered' : slotGap ? 'gap' : 'unknown',
      });
      if (slotGap) confirmedGap = true;
      start = stop;
    }

    const expected = slots[0]?.expected == null ? null : slots.reduce((sum, slot) => sum + (slot.expected ?? 0), 0);
    const covered = slots[0]?.covered == null ? null : slots.reduce((sum, slot) => sum + (slot.covered ?? 0), 0);
    const status = covered === null ? 'unknown' : slots.every((slot) => slot.status === 'covered') ? 'covered' : confirmedGap ? 'gap' : 'unknown';
    return { from, to, expected, covered, status, resets: dayResets, contributions, slots };
  });
  const nextSlotEnd = days[0].slots[0]?.to ?? nextRefreshAt;
  return {
    days, confirmedAccounts, unconfirmedAccounts, dailyDemand: estimate?.daily ?? null,
    nextRefreshAt: Math.min(nextRefreshAt, nextSlotEnd),
  };
}
