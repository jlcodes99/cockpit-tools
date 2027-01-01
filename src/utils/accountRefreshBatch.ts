import type { ClaudeAccount } from '../types/claude';
import { isCodexApiKeyAccount, isCodexNewApiAccount, type CodexAccount } from '../types/codex';
import type { CodexApiKeyUsageState } from '../services/codexApiKeyUsageRefreshService';

export interface AccountRefreshSummary {
  succeeded: number;
  failed: number;
  firstError?: string;
}

export async function refreshAccountBatch<T>(
  targets: readonly T[],
  refresh: (target: T) => Promise<unknown>,
) {
  let cursor = 0;
  let failed = 0;
  let succeeded = 0;
  let firstError: string | undefined;
  const worker = async () => {
    while (cursor < targets.length) {
      const target = targets[cursor++];
      try {
        if (await refresh(target) !== 'skipped') succeeded++;
      } catch (error) {
        failed++;
        firstError ??= String(error).replace(/^Error:\s*/, '');
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(3, targets.length) }, worker));
  return { failed, succeeded, firstError };
}

export async function refreshCodexCardAccounts(
  accounts: readonly CodexAccount[],
  actions: {
    refreshProvider: (account: CodexAccount) => Promise<CodexApiKeyUsageState | undefined>;
    refreshQuota: (id: string) => Promise<unknown>;
    reload: () => Promise<void>;
    unavailable: string;
  },
) {
  let reload = false;
  const result = await refreshAccountBatch(accounts, async (account) => {
    if (isCodexApiKeyAccount(account) && !isCodexNewApiAccount(account)) {
      const usage = await actions.refreshProvider(account);
      if (!usage) return 'skipped';
      if (usage.error || usage.unavailable) throw new Error(usage.error || actions.unavailable);
    } else {
      reload = true;
      await actions.refreshQuota(account.id);
    }
  });
  if (reload) await actions.reload();
  return result;
}

export async function refreshClaudeAccounts(
  accounts: readonly ClaudeAccount[],
  actions: {
    usesProvider: (account: ClaudeAccount) => boolean;
    refreshProvider: (account: ClaudeAccount) => Promise<string | void>;
    refreshQuota: (id: string) => Promise<ClaudeAccount>;
    reload: () => Promise<void>;
  },
) {
  let reload = false;
  const result = await refreshAccountBatch(accounts, async (account) => {
    if (actions.usesProvider(account)) {
      const error = await actions.refreshProvider(account);
      if (error) throw new Error(error);
    } else {
      reload = true;
      const updated = await actions.refreshQuota(account.id);
      if (updated.quota_error) throw new Error(updated.quota_error.message);
    }
  });
  if (reload) await actions.reload();
  return result;
}
