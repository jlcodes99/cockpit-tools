import { hydrateDurableUiSettings, previewDurableUiSetting, readDurableUiSetting, saveDurableUiSetting } from "./durableUiSettings";
import { getCodexAccountQuotaError } from "./codexProxyRuntimeError";
import type { TFunction } from "i18next";
import type { CodexAccount } from "../types/codex";
import {
  getCodexEffectiveQuotaPercentages,
  getCodexMonthlyCreditUsage,
  getCodexPlanFilterKey,
  getCodexQuotaWindows,
  getCodexSubscriptionExpiryBucket,
  isCodexApiKeyAccount,
  isCodexChatgptPlanAccount,
  isCodexNewApiAccount,
  isCodexPendingOAuthAccount,
  isCodexQuotaWindowPresent,
} from "../types/codex";
import type { CodexAccountGroup } from "../services/codexAccountGroupService";
import { splitValidityFilterValues } from "./accountValidityFilter";
import { compareCurrentAccountFirst } from "./currentAccountSort";
import {
  isCodexApiUsableReauthNotice,
  isCodexRefreshTokenReusedAccount,
} from "./codexSwitchAuthFailure";
import {
  normalizeAccountsOverviewScope,
  readAccountsOverviewFilterField,
  saveAccountsOverviewFilterField,
} from "./accountsOverviewFilterPersistence";
import {
  persistUserMemoryList,
  readUserMemoryList,
  restoreUserMemoryList,
  USER_MEMORY_LISTS,
} from "./userMemory";

export const CODEX_PRIMARY_PLAN_FILTER_KEYS = [
  "FREE",
  "PLUS",
  "PRO",
  "TEAM",
  "ENTERPRISE",
] as const;
const CODEX_SPECIAL_PLAN_FILTER_KEYS = new Set([
  "PENDING",
  "ERROR",
  "VALID",
  "ZERO_QUOTA",
  "EXPIRED",
]);

/** Special overview filter: accounts with exhausted primary/weekly quota. */
export const CODEX_ZERO_QUOTA_FILTER_VALUE = "ZERO_QUOTA";
/** Special overview filter: subscription expired (or access-token-only expired). */
export const CODEX_EXPIRED_FILTER_VALUE = "EXPIRED";

export const CODEX_OVERVIEW_FILTER_SCOPE =
  normalizeAccountsOverviewScope("Codex");
export const CODEX_OVERVIEW_FILTER_FIELDS = {
  searchQuery: "search_query",
  filterTypes: "filter_types",
  expiryFilter: "expiry_filter",
  tagFilter: "tags",
  groupFilter: "group_filter",
  activeGroupId: "active_group_id",
  sortBy: "sort_by",
  sortDirection: "sort_direction",
} as const;

export const CODEX_CUSTOM_SORT_ACTIVE_KEY =
  "agtools.codex.accounts.custom_sort_active.v1";
export const CODEX_CUSTOM_SORT_RESTORED_EVENT = "codex:custom-sort-restored";

export type CodexOverviewSortDirection = "asc" | "desc";

export interface CodexPlanFilterCounts {
  all: number;
  VALID: number;
  ERROR: number;
  ZERO_QUOTA: number;
  EXPIRED: number;
  counts: Record<string, number>;
}

export interface CodexOverviewFilterOption {
  value: string;
  label: string;
}

export function normalizeCodexPlanFilterValue(value: string): string {
  return value.trim().toUpperCase();
}

export function sortCodexPlanFilterKeys(values: string[]): string[] {
  const uniqueKeys = Array.from(
    new Set(values.map(normalizeCodexPlanFilterValue).filter(Boolean)),
  );
  const primaryOrder = new Map<string, number>(
    CODEX_PRIMARY_PLAN_FILTER_KEYS.map((key, index) => [key, index]),
  );
  return uniqueKeys.sort((left, right) => {
    const leftOrder = primaryOrder.get(left);
    const rightOrder = primaryOrder.get(right);
    if (leftOrder !== undefined || rightOrder !== undefined) {
      return (leftOrder ?? Number.MAX_SAFE_INTEGER) -
        (rightOrder ?? Number.MAX_SAFE_INTEGER);
    }
    return left.localeCompare(right);
  });
}

export function createCodexPlanFilterCounts(
  total: number,
): CodexPlanFilterCounts {
  return {
    all: total,
    VALID: 0,
    ERROR: 0,
    ZERO_QUOTA: 0,
    EXPIRED: 0,
    counts: {},
  };
}

/** OAuth-style quota exhausted: known weekly/hourly remaining percent is 0. */
export function isCodexOverviewAccountZeroQuota(account: CodexAccount): boolean {
  if (isCodexPendingOAuthAccount(account) || isCodexNewApiAccount(account)) {
    return false;
  }
  if (isCodexApiKeyAccount(account)) {
    return false;
  }
  const { quota } = account;
  if (!quota) return false;
  const { hourly, weekly } = getCodexEffectiveQuotaPercentages(quota);
  // Each reported window must have a valid, exhausted effective allowance.
  if (isCodexQuotaWindowPresent(quota, "hourly") && hourly !== 0) return false;
  if (isCodexQuotaWindowPresent(quota, "weekly") && weekly !== 0) return false;
  return hourly === 0 || weekly === 0;
}

export function isCodexOverviewAccountSubscriptionExpired(
  account: CodexAccount,
): boolean {
  if (isCodexPendingOAuthAccount(account) || isCodexNewApiAccount(account)) {
    return false;
  }
  if (isCodexApiKeyAccount(account)) return false;
  return getCodexSubscriptionExpiryBucket(account.subscription_active_until) === "expired";
}

export function incrementCodexPlanFilterCount(
  counts: CodexPlanFilterCounts,
  value: string,
): void {
  const key = normalizeCodexPlanFilterValue(value);
  if (!key) return;
  counts.counts[key] = (counts.counts[key] ?? 0) + 1;
}

function getCodexPlanFilterCount(
  counts: CodexPlanFilterCounts,
  value: string,
): number {
  return counts.counts[normalizeCodexPlanFilterValue(value)] ?? 0;
}

export function buildCodexPlanFilterOptions(
  counts: CodexPlanFilterCounts,
  options?: {
    includeValid?: boolean;
    includePending?: boolean;
    includeError?: boolean;
    includeZeroQuota?: boolean;
    includeExpired?: boolean;
    pendingLabel?: string;
    chatgptPlanLabel?: string;
    errorLabel?: string;
    zeroQuotaLabel?: string;
    expiredLabel?: string;
    validOption?: CodexOverviewFilterOption;
  },
): CodexOverviewFilterOption[] {
  const usedKeys = new Set<string>();
  const result: CodexOverviewFilterOption[] = [];

  for (const key of CODEX_PRIMARY_PLAN_FILTER_KEYS) {
    usedKeys.add(key);
    result.push({
      value: key,
      label: `${key} (${getCodexPlanFilterCount(counts, key)})`,
    });
  }

  Object.keys(counts.counts)
    .map(normalizeCodexPlanFilterValue)
    .filter(
      (key) =>
        key &&
        !usedKeys.has(key) &&
        !CODEX_SPECIAL_PLAN_FILTER_KEYS.has(key),
    )
    .sort((left, right) => left.localeCompare(right))
    .forEach((key) => {
      usedKeys.add(key);
      result.push({
        value: key,
        label: `${key === 'CHATGPT_PLAN' ? options?.chatgptPlanLabel ?? 'ChatGPT' : key} (${getCodexPlanFilterCount(counts, key)})`,
      });
    });

  if (options?.includePending ?? true) {
    result.push({
      value: "PENDING",
      label: `${options?.pendingLabel ?? "待授权"} (${getCodexPlanFilterCount(
        counts,
        "PENDING",
      )})`,
    });
  }
  if (options?.includeError ?? true) {
    result.push({
      value: "ERROR",
      label: `${options?.errorLabel ?? "ERROR"} (${counts.ERROR})`,
    });
  }
  if (options?.includeZeroQuota) {
    result.push({
      value: CODEX_ZERO_QUOTA_FILTER_VALUE,
      label: `${options.zeroQuotaLabel ?? "0% 额度"} (${counts.ZERO_QUOTA})`,
    });
  }
  if (options?.includeExpired) {
    result.push({
      value: CODEX_EXPIRED_FILTER_VALUE,
      label: `${options.expiredLabel ?? "已过期"} (${counts.EXPIRED})`,
    });
  }
  if (options?.includeValid && options.validOption) {
    result.push(options.validOption);
  }

  return result;
}

export function buildCodexOverviewSortOptions(
  t: TFunction,
): CodexOverviewFilterOption[] {
  return [
    {
      value: "created_at",
      label: t("common.shared.sort.createdAt", "按创建时间"),
    },
    {
      value: "weekly",
      label: t("codex.sort.weekly", "按周配额"),
    },
    {
      value: "hourly",
      label: t("codex.sort.hourly", "按5小时配额"),
    },
    {
      value: "credits",
      label: t("common.shared.sort.credits", "按剩余 Credits"),
    },
    {
      value: "weekly_reset",
      label: t("common.shared.sort.weeklyReset"),
    },
    {
      value: "hourly_reset",
      label: t("codex.sort.hourlyReset", "按5小时配额重置时间"),
    },
    {
      value: "subscription_expiry",
      label: t("codex.sort.subscriptionExpiry", "按订阅有效期"),
    },
    {
      value: "custom",
      label: t("common.shared.sort.custom"),
    },
  ];
}

export function buildCodexOverviewGroupFilterOptions(
  groups: CodexAccountGroup[],
): CodexOverviewFilterOption[] {
  return groups
    .map((group) => ({
      value: group.id,
      label: `${group.name} (${group.accountIds.length})`,
    }))
    .sort((left, right) => left.label.localeCompare(right.label));
}

export function collectCodexOverviewAvailableTags(
  accounts: CodexAccount[],
): string[] {
  const tags = new Set<string>();
  accounts.forEach((account) => {
    (account.tags || []).forEach((tag) => {
      const normalized = tag.trim().toLowerCase();
      if (normalized) tags.add(normalized);
    });
  });
  return Array.from(tags).sort((left, right) => left.localeCompare(right));
}

export function isCodexOverviewAccountAbnormal(
  account: CodexAccount,
): boolean {
  if (isCodexPendingOAuthAccount(account)) return false;
  if (isCodexRefreshTokenReusedAccount(account)) return false;
  // refresh_token 失效只影响官方客户端切号。只要 access_token 仍在 API
  // 服务的安全有效期内，该账号就仍是可用账号，不应计入“授权失败”。
  if (isCodexApiUsableReauthNotice(account)) return false;
  if (account.requires_reauth === true) return true;

  const rawMessage = getCodexAccountQuotaError(account.quota_error)?.message?.trim() ?? "";
  if (!rawMessage) return false;
  const lowerRawMessage = rawMessage.toLowerCase();
  const statusCode =
    rawMessage.match(/API 返回错误\s+(\d{3})/i)?.[1] ||
    rawMessage.match(/status[=: ]+(\d{3})/i)?.[1] ||
    "";
  const errorCode = (
    account.quota_error?.code ||
    rawMessage.match(/\[error_code:([^\]]+)\]/)?.[1] ||
    rawMessage.match(/error_code[=:]\s*([^,\]\s]+)/i)?.[1] ||
    ""
  )
    .trim()
    .toLowerCase();

  if (
    errorCode === "unsupported_country_region_territory" ||
    lowerRawMessage.includes("unsupported_country_region_territory") ||
    lowerRawMessage.includes("当前网络地区不支持刷新 codex 授权")
  ) {
    return false;
  }

  return (
    statusCode === "401" ||
    errorCode === "deactivated_workspace" ||
    errorCode === "refresh_token_expired" ||
    errorCode === "refresh_token_invalidated" ||
    errorCode === "token_invalidated" ||
    errorCode === "invalid_grant" ||
    errorCode === "invalid_token" ||
    lowerRawMessage.includes("deactivated_workspace") ||
    lowerRawMessage.includes("refresh_token_expired") ||
    lowerRawMessage.includes("refresh_token_invalidated") ||
    lowerRawMessage.includes("token_invalidated") ||
    lowerRawMessage.includes("refresh_token 已被其它客户端或实例使用过") ||
    lowerRawMessage.includes("your authentication token has been invalidated") ||
    lowerRawMessage.includes("401 unauthorized") ||
    lowerRawMessage.includes("invalid_grant") ||
    lowerRawMessage.includes("token 已过期且无 refresh_token") ||
    lowerRawMessage.includes("缺少 refresh_token") ||
    lowerRawMessage.includes("token 已过期且刷新失败") ||
    lowerRawMessage.includes("刷新 token 失败")
  );
}

interface CodexOverviewComparatorOptions {
  sortBy: string;
  sortDirection: CodexOverviewSortDirection;
  customSortOrder: string[];
  currentAccountId: string | null;
  resolveSubscriptionTimestamp: (account: CodexAccount) => number | null;
}

function getQuotaSortWindow(account: CodexAccount, weekly: boolean) {
  if (isCodexChatgptPlanAccount(account)) return undefined;
  return getCodexQuotaWindows(account.quota).find((window) => {
    const minutes = window.windowMinutes ?? (window.id === 'secondary' ? 10_080 : 300);
    return (minutes >= 10_079) === weekly;
  });
}

function getCreditSortValue(account: CodexAccount): number | undefined {
  if (isCodexApiKeyAccount(account)) return undefined;
  const credits = getCodexMonthlyCreditUsage(account.quota);
  return credits?.unlimited ? Number.POSITIVE_INFINITY : credits?.remaining;
}

export function createCodexOverviewAccountComparator({
  sortBy,
  sortDirection,
  customSortOrder,
  currentAccountId,
  resolveSubscriptionTimestamp,
}: CodexOverviewComparatorOptions): (
  left: CodexAccount,
  right: CodexAccount,
) => number {
  const customSortOrderIndex = new Map<string, number>();
  customSortOrder.forEach((accountId, index) => {
    customSortOrderIndex.set(accountId, index);
  });

  return (left, right) => {
    // Pinned accounts stay at the top under every sort mode; filtering still applies
    // to account overview lists so a filter never shows unrelated accounts.
    const pinnedDifference = Number(Boolean(right.pinned)) - Number(Boolean(left.pinned));
    if (pinnedDifference !== 0) {
      return pinnedDifference;
    }

    if (sortBy === "custom") {
      const leftIndex =
        customSortOrderIndex.get(left.id) ?? Number.MAX_SAFE_INTEGER;
      const rightIndex =
        customSortOrderIndex.get(right.id) ?? Number.MAX_SAFE_INTEGER;
      if (leftIndex !== rightIndex) {
        return leftIndex - rightIndex;
      }
      return right.created_at - left.created_at;
    }

    if (sortBy === "credits") {
      const leftCredits = getCreditSortValue(left);
      const rightCredits = getCreditSortValue(right);
      if (leftCredits === rightCredits) return 0;
      if (leftCredits == null) return 1;
      if (rightCredits == null) return -1;
      return sortDirection === "desc"
        ? rightCredits - leftCredits
        : leftCredits - rightCredits;
    }

    const cockpitApiPriority =
      Number(!isCodexNewApiAccount(left)) -
      Number(!isCodexNewApiAccount(right));
    if (cockpitApiPriority !== 0) {
      return cockpitApiPriority;
    }

    const currentFirstDiff = compareCurrentAccountFirst(
      left.id,
      right.id,
      currentAccountId,
    );
    if (currentFirstDiff !== 0) {
      return currentFirstDiff;
    }

    if (sortBy === "created_at") {
      const diff = right.created_at - left.created_at;
      return sortDirection === "desc" ? diff : -diff;
    }
    if (sortBy === "weekly_reset" || sortBy === "hourly_reset") {
      const leftReset = getQuotaSortWindow(left, sortBy === "weekly_reset")?.resetTime ?? null;
      const rightReset = getQuotaSortWindow(right, sortBy === "weekly_reset")?.resetTime ?? null;
      if (leftReset == null && rightReset == null) return 0;
      if (leftReset == null) return 1;
      if (rightReset == null) return -1;
      return sortDirection === "desc"
        ? rightReset - leftReset
        : leftReset - rightReset;
    }
    if (sortBy === "subscription_expiry") {
      const leftExpiry = resolveSubscriptionTimestamp(left);
      const rightExpiry = resolveSubscriptionTimestamp(right);
      if (leftExpiry == null && rightExpiry == null) return 0;
      if (leftExpiry == null) return 1;
      if (rightExpiry == null) return -1;
      return sortDirection === "desc"
        ? rightExpiry - leftExpiry
        : leftExpiry - rightExpiry;
    }

    const leftValue = getQuotaSortWindow(left, sortBy === "weekly")?.percentage;
    const rightValue = getQuotaSortWindow(right, sortBy === "weekly")?.percentage;
    if (leftValue == null && rightValue == null) return 0;
    if (leftValue == null) return 1;
    if (rightValue == null) return -1;
    return sortDirection === "desc"
      ? rightValue - leftValue
      : leftValue - rightValue;
  };
}

interface FilterCodexOverviewAccountsOptions {
  accounts: CodexAccount[];
  groups: CodexAccountGroup[];
  searchQuery: string;
  filterTypes: string[];
  tagFilter: string[];
  groupFilter: string[];
  activeGroupId: string | null;
  resolveDisplayName: (account: CodexAccount) => string;
  compareAccounts: (left: CodexAccount, right: CodexAccount) => number;
  isAbnormalAccount?: (account: CodexAccount) => boolean;
  resolveAccountId?: (account: CodexAccount) => string;
  resolvePlanKey?: (account: CodexAccount) => string;
  isZeroQuotaAccount?: (account: CodexAccount) => boolean;
  isSubscriptionExpiredAccount?: (account: CodexAccount) => boolean;
}

export function filterAndSortCodexOverviewAccounts({
  accounts,
  groups,
  searchQuery,
  filterTypes,
  tagFilter,
  groupFilter,
  activeGroupId,
  resolveDisplayName,
  compareAccounts,
  isAbnormalAccount = isCodexOverviewAccountAbnormal,
  resolveAccountId = (account) => account.id,
  resolvePlanKey = getCodexPlanFilterKey,
  isZeroQuotaAccount = isCodexOverviewAccountZeroQuota,
  isSubscriptionExpiredAccount = isCodexOverviewAccountSubscriptionExpired,
}: FilterCodexOverviewAccountsOptions): CodexAccount[] {
  let result = [...accounts];
  if (searchQuery.trim()) {
    const query = searchQuery.toLowerCase();
    result = result.filter((account) =>
      resolveDisplayName(account).toLowerCase().includes(query),
    );
  }
  if (filterTypes.length > 0) {
    const { requireValidAccounts, selectedTypes } =
      splitValidityFilterValues(filterTypes);
    if (requireValidAccounts) {
      result = result.filter((account) => !isAbnormalAccount(account));
    }
    if (selectedTypes.size > 0) {
      result = result.filter((account) => {
        const matchesSpecial =
          (selectedTypes.has("ERROR") && isAbnormalAccount(account)) ||
          (selectedTypes.has(CODEX_ZERO_QUOTA_FILTER_VALUE) &&
            isZeroQuotaAccount(account)) ||
          (selectedTypes.has(CODEX_EXPIRED_FILTER_VALUE) &&
            isSubscriptionExpiredAccount(account));
        const planKeys = Array.from(selectedTypes).filter(
          (key) =>
            key !== "ERROR" &&
            key !== CODEX_ZERO_QUOTA_FILTER_VALUE &&
            key !== CODEX_EXPIRED_FILTER_VALUE,
        );
        if (planKeys.length === 0) {
          return matchesSpecial;
        }
        const matchesPlan = selectedTypes.has(resolvePlanKey(account));
        // Multi-select is OR across plan tiers and special status filters.
        return matchesPlan || matchesSpecial;
      });
    }
  }
  if (tagFilter.length > 0) {
    const selectedTags = new Set(
      tagFilter.map((tag) => tag.trim().toLowerCase()),
    );
    result = result.filter((account) =>
      (account.tags || [])
        .map((tag) => tag.trim().toLowerCase())
        .some((tag) => selectedTags.has(tag)),
    );
  }
  if (groupFilter.length > 0) {
    const existingGroupIds = new Set(groups.map((group) => group.id));
    const activeFilter = groupFilter.filter((id) => existingGroupIds.has(id));
    if (activeFilter.length > 0) {
      const groupAccountIds = new Set<string>();
      const selectedGroupIds = new Set(activeFilter);
      for (const group of groups) {
        if (selectedGroupIds.has(group.id)) {
          for (const accountId of group.accountIds) {
            groupAccountIds.add(accountId);
          }
        }
      }
      result = result.filter((account) => groupAccountIds.has(resolveAccountId(account)));
    }
  }
  if (activeGroupId === "__ungrouped__") {
    const grouped = new Set(groups.flatMap(group => group.accountIds));
    result = result.filter(account => !grouped.has(resolveAccountId(account)));
  } else if (activeGroupId) {
    const scopedGroup = groups.find((group) => group.id === activeGroupId);
    if (!scopedGroup) {
      return [];
    }
    const scopedIds = new Set(scopedGroup.accountIds);
    result = result.filter((account) => scopedIds.has(resolveAccountId(account)));
  }
  result.sort(compareAccounts);
  return result;
}

export function readCodexCustomSortOrder(): string[] {
  return readUserMemoryList(USER_MEMORY_LISTS.codexCustomSort);
}

export function writeCodexCustomSortOrder(accountIds: string[]): void {
  persistUserMemoryList(USER_MEMORY_LISTS.codexCustomSort, accountIds);
}

export function readCodexCustomSortActive(): boolean {
  return readDurableUiSetting(CODEX_CUSTOM_SORT_ACTIVE_KEY) === "1";
}

export function writeCodexCustomSortActive(active: boolean): void {
  const value = active ? "1" : "0";
  if (readDurableUiSetting(CODEX_CUSTOM_SORT_ACTIVE_KEY) !== value) {
    previewDurableUiSetting(CODEX_CUSTOM_SORT_ACTIVE_KEY, value);
  }
}

export async function restoreCodexCustomSortOrder(accountIds: string[], active: boolean): Promise<void> {
  await hydrateDurableUiSettings();
  await restoreUserMemoryList(USER_MEMORY_LISTS.codexCustomSort, accountIds);
  const savedSort = readAccountsOverviewFilterField<string>(
    CODEX_OVERVIEW_FILTER_SCOPE, CODEX_OVERVIEW_FILTER_FIELDS.sortBy, "created_at",
  );
  const sortBy = active ? "custom" : savedSort === "custom" ? "created_at" : savedSort;
  await saveAccountsOverviewFilterField(CODEX_OVERVIEW_FILTER_SCOPE, CODEX_OVERVIEW_FILTER_FIELDS.sortBy, sortBy);
  // Imports must surface failures instead of reporting that the mode was restored.
  await saveDurableUiSetting(CODEX_CUSTOM_SORT_ACTIVE_KEY, active ? "1" : "0", true);
  window.dispatchEvent(new Event(CODEX_CUSTOM_SORT_RESTORED_EVENT));
}
