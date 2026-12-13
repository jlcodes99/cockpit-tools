import { create } from 'zustand';
import type { PlatformId } from '../types/platform';
import { emitAccountsChanged, emitCurrentAccountChanged } from '../utils/accountSyncEvents';
import { replaceLegacyAccountDisplayCache, toProviderAccountDisplayCache } from '../utils/providerAccountDisplayCache';
import { refreshAccountBatch } from '../utils/accountRefreshBatch';

type ProviderUsage = {
  inlineSuggestionsUsedPercent: number | null;
  chatMessagesUsedPercent: number | null;
  premiumRequestsUsedPercent?: number | null;
  inlineIncluded?: boolean;
  chatIncluded?: boolean;
  premiumIncluded?: boolean;
  allowanceResetAt?: number | null;
  remainingCompletions?: number | null;
  remainingChat?: number | null;
  remainingPremiumRequests?: number | null;
  totalCompletions?: number | null;
  totalChat?: number | null;
  totalPremiumRequests?: number | null;
  usedPremiumRequests?: number | null;
};

type ProviderAccountAugmentation = {
  id: string;
  email?: string | null;
  plan_type?: string | null;
  quota?: unknown;
  quota_error?: { message: string } | null;
  quota_query_last_error?: string | null;
};

type ProviderService<TAccount> = {
  listAccounts: () => Promise<TAccount[]>;
  deleteAccount: (accountId: string) => Promise<void>;
  deleteAccounts: (accountIds: string[]) => Promise<void>;
  injectAccount: (accountId: string) => Promise<unknown>;
  refreshToken: (accountId: string) => Promise<TAccount>;
  refreshAllTokens: () => Promise<unknown>;
  importFromJson: (jsonContent: string) => Promise<TAccount[]>;
  exportAccounts: (accountIds: string[]) => Promise<string>;
  updateAccountTags: (accountId: string, tags: string[]) => Promise<TAccount>;
};

type ProviderMapper<TAccount> = {
  getDisplayEmail: (account: TAccount) => string;
  getPlanBadge: (account: TAccount) => string;
  getUsage: (account: TAccount) => ProviderUsage;
};

type ProviderStoreOptions = {
  platformId: PlatformId;
  currentAccountIdKey?: string;
  resolveCurrentAccountId?: () => Promise<string | null>;
  /** 后端可能合法返回 null（如关闭「切号同步官方登录」），允许清空当前账号。 */
  acceptEmptyCurrentAccountId?: boolean;
  persistCurrentAccountId?: boolean;
  hydrateCurrentAccountId?: boolean;
  preserveSourceQuota?: boolean;
};

export interface ProviderAccountStoreState<TAccount> {
  accounts: TAccount[];
  currentAccountId: string | null;
  loading: boolean;
  error: string | null;
  fetchCurrentAccountId: () => Promise<string | null>;
  setCurrentAccountId: (accountId: string | null) => void;
  fetchAccounts: () => Promise<void>;
  switchAccount: (accountId: string) => Promise<void>;
  touchLastUsed: (accountId: string) => void;
  deleteAccounts: (accountIds: string[]) => Promise<void>;
  refreshToken: (accountId: string) => Promise<void>;
  refreshSelectedTokens: (accountIds: string[]) => ReturnType<typeof refreshAccountBatch>;
  refreshAllTokens: () => Promise<void>;
  importFromJson: (jsonContent: string) => Promise<TAccount[]>;
  exportAccounts: (accountIds: string[]) => Promise<string>;
  updateAccountTags: (accountId: string, tags: string[], options?: { deferRefresh?: boolean }) => Promise<TAccount>;
}

export function createProviderAccountStore<TAccount extends ProviderAccountAugmentation>(
  cacheKey: string,
  service: ProviderService<TAccount>,
  mapper: ProviderMapper<TAccount>,
  options: ProviderStoreOptions,
) {
  const currentAccountIdKey = options?.currentAccountIdKey ?? null;
  const hasCurrentAccountResolver = typeof options?.resolveCurrentAccountId === 'function';
  const acceptEmptyCurrentAccountId = options?.acceptEmptyCurrentAccountId === true;
  const shouldPersistCurrentAccountId =
    options?.persistCurrentAccountId ?? !hasCurrentAccountResolver;
  const shouldHydrateCurrentAccountId =
    options?.hydrateCurrentAccountId ?? shouldPersistCurrentAccountId;
  let allowNextEmptyAccountList = false;
  let allowNextEmptyCurrentAccountId = false;
  let fetchAccountsSeq = { current: 0 };
  let fetchCurrentAccountSeq = 0;

  const loadCachedAccounts = (): TAccount[] => {
    try {
      const raw = localStorage.getItem(cacheKey);
      if (!raw) return [];
      const parsed = JSON.parse(raw);
      if (!Array.isArray(parsed)) return [];
      const cached = parsed.filter((account): account is TAccount => typeof account?.id === 'string')
        .map(account => toProviderAccountDisplayCache(account, options.platformId));
      replaceLegacyAccountDisplayCache(cacheKey, raw, JSON.stringify(cached));
      return cached;
    } catch {
      return [];
    }
  };

  const persistAccountsCache = (accounts: TAccount[]) => {
    try {
      localStorage.setItem(cacheKey, JSON.stringify(accounts.map(account => toProviderAccountDisplayCache(account, options.platformId))));
    } catch {
      // ignore cache write failures
    }
  };

  const loadCurrentAccountId = (): string | null => {
    if (!currentAccountIdKey || !shouldHydrateCurrentAccountId) {
      return null;
    }

    try {
      const raw = localStorage.getItem(currentAccountIdKey);
      const value = raw?.trim();
      return value ? value : null;
    } catch {
      return null;
    }
  };

  const persistCurrentAccountId = (accountId: string | null) => {
    if (!currentAccountIdKey || !shouldPersistCurrentAccountId) {
      return;
    }

    try {
      if (accountId) {
        localStorage.setItem(currentAccountIdKey, accountId);
      } else {
        localStorage.removeItem(currentAccountIdKey);
      }
    } catch {
      // ignore cache write failures
    }
  };

  const normalizeCurrentAccountId = (
    accountId: string | null | undefined,
    accounts: TAccount[],
  ): string | null => {
    const value = accountId?.trim();
    if (!value) return null;
    if (accounts.length === 0) return value;
    return accounts.some((account) => account.id === value) ? value : null;
  };

  const mapAccountsForUnifiedView = (accounts: TAccount[]): TAccount[] => {
    return accounts.map((account) => {
      const email = mapper.getDisplayEmail(account);
      const usage = mapper.getUsage(account);
      const hourlyPct =
        usage.inlineSuggestionsUsedPercent ?? usage.chatMessagesUsedPercent;
      const weeklyPct =
        usage.chatMessagesUsedPercent ?? usage.inlineSuggestionsUsedPercent;
      const quota =
        hourlyPct == null && weeklyPct == null
          ? undefined
          : {
              hourly_percentage: hourlyPct ?? 0,
              weekly_percentage: weeklyPct ?? 0,
              hourly_reset_time: usage.allowanceResetAt ?? null,
              weekly_reset_time: usage.allowanceResetAt ?? null,
              raw_data: {
                remainingCompletions: usage.remainingCompletions,
                remainingChat: usage.remainingChat,
                remainingPremiumRequests: usage.remainingPremiumRequests,
                totalCompletions: usage.totalCompletions,
                totalChat: usage.totalChat,
                totalPremiumRequests: usage.totalPremiumRequests,
                usedPremiumRequests: usage.usedPremiumRequests,
                premiumRequestsUsedPercent: usage.premiumRequestsUsedPercent ?? null,
                inlineIncluded: usage.inlineIncluded === true,
                chatIncluded: usage.chatIncluded === true,
                premiumIncluded: usage.premiumIncluded === true,
              },
            };

      return {
        ...account,
        email,
        plan_type: mapper.getPlanBadge(account),
        quota: options.preserveSourceQuota ? account.quota : quota,
      };
    });
  };

  return create<ProviderAccountStoreState<TAccount>>((set, get) => ({
    accounts: loadCachedAccounts(),
    currentAccountId: loadCurrentAccountId(),
    loading: false,
    error: null,

    fetchCurrentAccountId: async () => {
      const requestId = ++fetchCurrentAccountSeq;
      const accounts = get().accounts;

      if (accounts.length === 0) {
        set({ currentAccountId: null });
        persistCurrentAccountId(null);
        return null;
      }

      if (!options?.resolveCurrentAccountId) {
        const currentAccountId = normalizeCurrentAccountId(get().currentAccountId, accounts);
        set({ currentAccountId });
        persistCurrentAccountId(currentAccountId);
        return currentAccountId;
      }

      try {
        const resolvedAccountId = await options.resolveCurrentAccountId();
        if (requestId !== fetchCurrentAccountSeq) {
          return get().currentAccountId;
        }
        if (
          !resolvedAccountId &&
          get().currentAccountId &&
          accounts.length > 0 &&
          !acceptEmptyCurrentAccountId &&
          !allowNextEmptyCurrentAccountId
        ) {
          console.warn(
            `[Provider Store] 忽略异常空当前账号，保留本地缓存: ${cacheKey}`,
          );
          return get().currentAccountId;
        }
        allowNextEmptyCurrentAccountId = false;
        const currentAccountId = normalizeCurrentAccountId(resolvedAccountId, accounts);
        set({ currentAccountId });
        persistCurrentAccountId(currentAccountId);
        return currentAccountId;
      } catch (error) {
        if (requestId !== fetchCurrentAccountSeq) {
          return get().currentAccountId;
        }
        console.error(`[Provider Store] Failed to resolve current account for ${cacheKey}:`, error);
        const currentAccountId = normalizeCurrentAccountId(get().currentAccountId, accounts);
        set({ currentAccountId });
        persistCurrentAccountId(currentAccountId);
        return currentAccountId;
      } finally {
        if (requestId === fetchCurrentAccountSeq) {
          allowNextEmptyCurrentAccountId = false;
        }
      }
    },

    setCurrentAccountId: (accountId: string | null) => {
      fetchCurrentAccountSeq += 1;
      const currentAccountId = normalizeCurrentAccountId(accountId, get().accounts);
      set({ currentAccountId });
      persistCurrentAccountId(currentAccountId);
    },

    fetchAccounts: async () => {
      const requestId = ++fetchAccountsSeq.current;
      set({ loading: true, error: null });
      try {
        const accounts = await service.listAccounts();
        if (requestId !== fetchAccountsSeq.current) {
          return;
        }
        if (accounts.length === 0 && get().accounts.length > 0 && !allowNextEmptyAccountList) {
          console.warn(`[Provider Store] 忽略异常空账号列表，保留本地缓存: ${cacheKey}`);
          set({ loading: false });
          return;
        }
        allowNextEmptyAccountList = false;
        const mapped = mapAccountsForUnifiedView(accounts);
        set({ accounts: mapped, loading: false });
        persistAccountsCache(mapped);
        await get().fetchCurrentAccountId();
      } catch (e) {
        if (requestId !== fetchAccountsSeq.current) {
          return;
        }
        set({ error: String(e), loading: false });
      } finally {
        if (requestId === fetchAccountsSeq.current) {
          allowNextEmptyAccountList = false;
        }
      }
    },

    deleteAccounts: async (accountIds: string[]) => {
      if (accountIds.length === 0) return;
      const previousCurrentAccountId = get().currentAccountId;
      const deleteIdSet = new Set(accountIds);
      allowNextEmptyAccountList = get().accounts.every((account) =>
        deleteIdSet.has(account.id),
      );
      allowNextEmptyCurrentAccountId = previousCurrentAccountId
        ? deleteIdSet.has(previousCurrentAccountId)
        : false;
      try {
        if (accountIds.length === 1) {
          await service.deleteAccount(accountIds[0]);
        } else {
          await service.deleteAccounts(accountIds);
        }
        await get().fetchAccounts();
        await emitAccountsChanged({
          platformId: options.platformId,
          reason: 'delete',
        });
        const nextCurrentAccountId = get().currentAccountId;
        if (previousCurrentAccountId !== nextCurrentAccountId) {
          await emitCurrentAccountChanged({
            platformId: options.platformId,
            accountId: nextCurrentAccountId,
            reason: 'delete',
          });
        }
      } finally {
        allowNextEmptyAccountList = false;
        allowNextEmptyCurrentAccountId = false;
      }
    },

    switchAccount: async (accountId: string) => {
      await service.injectAccount(accountId);
      // acceptEmpty：以后端为准（如 Grok 关闭「切号同步官方登录」时无当前账号）。
      // 其他平台仍乐观写入当前账号，再拉取列表/状态。
      if (acceptEmptyCurrentAccountId && hasCurrentAccountResolver) {
        allowNextEmptyCurrentAccountId = true;
        get().touchLastUsed(accountId);
        await get().fetchAccounts();
      } else {
        get().setCurrentAccountId(accountId);
        get().touchLastUsed(accountId);
        await get().fetchAccounts();
      }
      await emitCurrentAccountChanged({
        platformId: options.platformId,
        accountId: get().currentAccountId,
        reason: 'switch',
      });
    },

    touchLastUsed: (accountId: string) => {
      const accounts = get().accounts.map((account) => {
        if (account.id !== accountId) return account;
        // 后端以秒级 UTC 时间戳存储 last_used，这里也用秒，保持与 fetchAccounts 回流值一致
        return { ...account, last_used: Math.floor(Date.now() / 1000) };
      });
      set({ accounts });
      persistAccountsCache(accounts);
    },

    refreshToken: async (accountId: string) => {
      let error: unknown;
      try {
        await service.refreshToken(accountId);
      } catch (err) {
        error = err;
      }
      await get().fetchAccounts();
      if (error) {
        throw error;
      }
    },

    refreshSelectedTokens: async (accountIds) => {
      const result = await refreshAccountBatch([...new Set(accountIds)], async (id) => {
        const account = await service.refreshToken(id);
        const error = account.quota_error?.message || account.quota_query_last_error?.trim();
        if (error) throw new Error(error);
      });
      if (accountIds.length) await get().fetchAccounts();
      return result;
    },

    refreshAllTokens: async () => {
      let error: unknown;
      try {
        await service.refreshAllTokens();
      } catch (err) {
        error = err;
      }
      await get().fetchAccounts();
      if (error) {
        throw error;
      }
    },

    importFromJson: async (jsonContent: string) => {
      const accounts = await service.importFromJson(jsonContent);
      await get().fetchAccounts();
      await emitAccountsChanged({
        platformId: options.platformId,
        reason: 'import',
      });
      return accounts;
    },

    exportAccounts: async (accountIds: string[]) => {
      return await service.exportAccounts(accountIds);
    },

    updateAccountTags: async (accountId: string, tags: string[], updateOptions) => {
      const account = await service.updateAccountTags(accountId, tags);
      if (!updateOptions?.deferRefresh) await get().fetchAccounts();
      return account;
    },
  }));
}
