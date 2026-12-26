import type { Account } from '../types/account';
import type { DisplayGroup, GroupSettings } from '../services/groupService';
import {
  calculateGroupQuota,
  calculateOverallQuota,
} from '../services/groupService';
import {
  getAntigravityGroupResetTimestamp,
  getAntigravityWeeklyResetTimestamp,
} from '../presentation/platformAccountPresentation';
import { resolveEffectiveAntigravityQuota } from './antigravityQuotaReset';
import { compareCurrentAccountFirst } from './currentAccountSort';

export type AntigravitySortDirection = 'asc' | 'desc';

export const ANTIGRAVITY_RESET_SORT_PREFIX = 'reset:';
export const ANTIGRAVITY_WEEKLY_RESET_SORT_BY = 'weekly_reset';
export const DEFAULT_ANTIGRAVITY_SORT_BY = 'overall';
export const DEFAULT_ANTIGRAVITY_SORT_DIRECTION: AntigravitySortDirection = 'desc';

const getAccountQuotas = (account: Account, now: number): Record<string, number> => {
  const quotas: Record<string, number> = {};
  const effectiveQuota = resolveEffectiveAntigravityQuota(
    account.quota,
    now,
    Boolean(account.disabled),
  );
  if (!effectiveQuota?.models) {
    return quotas;
  }
  for (const model of effectiveQuota.models) {
    quotas[model.name] = model.percentage;
  }
  return quotas;
};

const toDirectionValue = (diff: number, direction: AntigravitySortDirection) =>
  direction === 'desc' ? diff : -diff;

const buildGroupSettings = (displayGroups: DisplayGroup[]): GroupSettings => {
  const settings: GroupSettings = {
    groupMappings: {},
    groupNames: {},
    groupOrder: displayGroups.map((group) => group.id),
    updatedAt: 0,
    updatedBy: 'desktop',
  };

  for (const group of displayGroups) {
    settings.groupNames[group.id] = group.name;
    for (const modelId of group.models) {
      settings.groupMappings[modelId] = group.id;
    }
  }
  return settings;
};

const compareByCreatedAt = (
  a: Account,
  b: Account,
  direction: AntigravitySortDirection,
) => toDirectionValue(b.created_at - a.created_at, direction);

const compareByLastSwitchedAt = (
  a: Account,
  b: Account,
  direction: AntigravitySortDirection,
) => {
  const aTime = a.last_switched_at ?? 0;
  const bTime = b.last_switched_at ?? 0;
  if (aTime <= 0) return bTime > 0 ? 1 : 0;
  if (bTime <= 0) return -1;
  return toDirectionValue(bTime - aTime, direction);
};

const compareByGroupReset = (
  a: Account,
  b: Account,
  direction: AntigravitySortDirection,
  group: DisplayGroup,
) => {
  const aReset = getAntigravityGroupResetTimestamp(a, group);
  const bReset = getAntigravityGroupResetTimestamp(b, group);
  if (aReset === null && bReset === null) return 0;
  if (aReset === null) return 1;
  if (bReset === null) return -1;
  return toDirectionValue(bReset - aReset, direction);
};

const compareByWeeklyReset = (
  a: Account,
  b: Account,
  direction: AntigravitySortDirection,
  now: number,
  cache: Map<Account, number | null>,
) => {
  const getReset = (account: Account) => {
    if (!cache.has(account)) {
      cache.set(account, getAntigravityWeeklyResetTimestamp(account, now));
    }
    return cache.get(account) ?? null;
  };
  const aReset = getReset(a);
  const bReset = getReset(b);
  if (aReset === null && bReset === null) return 0;
  if (aReset === null) return 1;
  if (bReset === null) return -1;
  return toDirectionValue(bReset - aReset, direction);
};

export interface AntigravityAccountSortOptions {
  sortBy: string;
  sortDirection: AntigravitySortDirection;
  displayGroups: DisplayGroup[];
  currentAccountId?: string | null;
  customSortOrderIndex?: Map<string, number> | null;
}

export const normalizeAntigravitySortBy = (sortBy: string | null | undefined) => {
  const value = sortBy?.trim();
  return value ? value : DEFAULT_ANTIGRAVITY_SORT_BY;
};

export const normalizeAntigravitySortDirection = (
  sortDirection: string | null | undefined,
): AntigravitySortDirection => (sortDirection === 'asc' ? 'asc' : 'desc');

// Create a fresh comparator per sort. A reset can change effective quotas
// without changing the account objects or the selected sort option.
export const createAntigravityAccountComparator = ({
  sortBy,
  sortDirection,
  displayGroups,
  currentAccountId,
  customSortOrderIndex,
}: AntigravityAccountSortOptions) => {
  const normalizedSortBy = normalizeAntigravitySortBy(sortBy);
  const resetGroup = normalizedSortBy.startsWith(ANTIGRAVITY_RESET_SORT_PREFIX)
    ? displayGroups.find(({ id }) => id === normalizedSortBy.slice(ANTIGRAVITY_RESET_SORT_PREFIX.length))
    : undefined;
  const settings = normalizedSortBy !== 'default' && normalizedSortBy !== 'overall'
    && displayGroups.some(({ id }) => id === normalizedSortBy)
    ? buildGroupSettings(displayGroups)
    : undefined;
  const now = Date.now();
  const scores = new Map<Account, { group: number; overall: number }>();
  const weeklyResetTimes = new Map<Account, number | null>();
  const score = (account: Account) => {
    const cached = scores.get(account);
    if (cached) return cached;

    const quotas = getAccountQuotas(account, now);
    const value = {
      group: settings ? calculateGroupQuota(normalizedSortBy, quotas, settings) ?? 0 : 0,
      overall: calculateOverallQuota(quotas),
    };
    scores.set(account, value);
    return value;
  };

  return (a: Account, b: Account) => {
    if (normalizedSortBy === 'custom') {
      const aIndex = customSortOrderIndex?.get(a.id) ?? Number.MAX_SAFE_INTEGER;
      const bIndex = customSortOrderIndex?.get(b.id) ?? Number.MAX_SAFE_INTEGER;
      if (aIndex !== bIndex) {
        return aIndex - bIndex;
      }
      return b.created_at - a.created_at;
    }

    if (normalizedSortBy === 'last_switched_at') {
      return compareByLastSwitchedAt(a, b, sortDirection);
    }

    const currentFirstDiff = compareCurrentAccountFirst(a.id, b.id, currentAccountId);
    if (currentFirstDiff !== 0) {
      return currentFirstDiff;
    }

    if (normalizedSortBy === 'created_at') {
      return compareByCreatedAt(a, b, sortDirection);
    }

    if (resetGroup) {
      return compareByGroupReset(a, b, sortDirection, resetGroup);
    }

    if (normalizedSortBy === ANTIGRAVITY_WEEKLY_RESET_SORT_BY) {
      return compareByWeeklyReset(a, b, sortDirection, now, weeklyResetTimes);
    }

    const aScore = score(a);
    const bScore = score(b);
    return toDirectionValue(bScore.group - aScore.group || bScore.overall - aScore.overall, sortDirection);
  };
};
