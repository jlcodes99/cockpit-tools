import { getGeminiTierBadge } from '../../presentation/geminiAccountPresentation';
import type { GeminiDesktopAccount, GeminiUsageSnapshot } from '../../types/geminiDesktop';

export const GEMINI_SORTS = ['default', 'created', 'fiveHour', 'weekly', 'credits', 'lastSwitched'] as const;
export const GEMINI_UNKNOWN_PLAN = ':unknown';
export const GEMINI_NO_TAG = ':untagged';
type GeminiSort = typeof GEMINI_SORTS[number];

export interface GeminiOverviewPreferences {
  view: 'cards' | 'list';
  plans: string[];
  tags: string[];
  sort: GeminiSort;
  groupByTag: boolean;
}

const PREFERENCES_KEY = 'agtools.gemini_desktop.overview.v1';

function readStringArray(value: unknown, legacyValue?: unknown): string[] {
  if (Array.isArray(value)) {
    return [...new Set(value.filter((item): item is string => typeof item === 'string' && item.trim().length > 0))];
  }
  if (typeof legacyValue === 'string' && legacyValue.trim().length > 0) {
    return [legacyValue];
  }
  return [];
}

export function readGeminiOverviewPreferences(): GeminiOverviewPreferences {
  const defaults: GeminiOverviewPreferences = {
    view: 'cards',
    plans: [],
    tags: [],
    sort: 'default',
    groupByTag: false,
  };
  try {
    const saved = JSON.parse(localStorage.getItem(PREFERENCES_KEY) ?? 'null');
    if (!saved || typeof saved !== 'object') return defaults;
    return {
      view: saved.view === 'list' ? 'list' : 'cards',
      plans: readStringArray(saved.plans, saved.plan),
      tags: readStringArray(saved.tags, saved.tag),
      sort: GEMINI_SORTS.includes(saved.sort) ? saved.sort : defaults.sort,
      groupByTag: saved.groupByTag === true,
    };
  } catch {
    return defaults;
  }
}

export function saveGeminiOverviewPreferences(value: GeminiOverviewPreferences) {
  try {
    localStorage.setItem(PREFERENCES_KEY, JSON.stringify(value));
  } catch {
    // Persistence is optional.
  }
}

export function filterGeminiAccounts(
  accounts: GeminiDesktopAccount[],
  preferences: GeminiOverviewPreferences,
  search: string,
  mask: (value: string) => string,
  lastSuccessfulUsage: Record<string, GeminiUsageSnapshot>,
) {
  const query = search.trim().toLocaleLowerCase();
  const selectedPlans = new Set(preferences.plans);
  const selectedTags = new Set(preferences.tags);

  const filtered = accounts.filter((account) => {
    const plan = getGeminiTierBadge(account).raw ?? GEMINI_UNKNOWN_PLAN;
    if (selectedPlans.size > 0 && !selectedPlans.has(plan)) return false;

    if (selectedTags.size > 0) {
      const normalizedTags = account.tags.map((tag) => tag.trim()).filter(Boolean);
      const matchesUntagged = selectedTags.has(GEMINI_NO_TAG) && normalizedTags.length === 0;
      const matchesTag = normalizedTags.some((tag) => selectedTags.has(tag));
      if (!matchesUntagged && !matchesTag) return false;
    }

    return !query || [account.email, account.display_name, account.user_alias, account.note, ...account.tags]
      .some((value) => value && mask(value).toLocaleLowerCase().includes(query));
  });

  if (preferences.sort === 'default') return filtered;

  const sortValue = (account: GeminiDesktopAccount) => {
    const usage = account.usage?.status === 'ok' ? account.usage : lastSuccessfulUsage[account.id];
    switch (preferences.sort) {
      case 'created': return account.created_at;
      case 'fiveHour': return usage?.five_hour?.pct_used;
      case 'weekly': return usage?.weekly?.pct_used;
      case 'credits': return usage?.overage_credits?.credits_remaining;
      case 'lastSwitched': return account.last_switched_at;
    }
  };
  return filtered.sort((a, b) => {
    const left = sortValue(a);
    const right = sortValue(b);
    if (left == null) return right == null ? 0 : 1;
    if (right == null) return -1;
    return right - left;
  });
}

export function groupGeminiAccounts(accounts: GeminiDesktopAccount[], preferences: GeminiOverviewPreferences) {
  if (!preferences.groupByTag) return [{ tag: null, accounts }];
  const selectedTags = new Set(preferences.tags);
  const groups = new Map<string, GeminiDesktopAccount[]>();
  for (const account of accounts) {
    const accountTags = account.tags.map((tag) => tag.trim()).filter(Boolean);
    const groupKeys = selectedTags.size > 0
      ? (accountTags.length > 0 ? accountTags.filter((tag) => selectedTags.has(tag)) : [GEMINI_NO_TAG])
      : (accountTags.length > 0 ? accountTags : [GEMINI_NO_TAG]);
    const finalKeys = groupKeys.length > 0 ? groupKeys : [GEMINI_NO_TAG];
    for (const tag of finalKeys) {
      let group = groups.get(tag);
      if (!group) groups.set(tag, group = []);
      group.push(account);
    }
  }
  return Array.from(groups, ([tag, members]) => ({ tag, accounts: members }));
}
