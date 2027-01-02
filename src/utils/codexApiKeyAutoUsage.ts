import {
  isCodexApiKeyAccount,
  isCodexNewApiAccount,
  type CodexAccount,
} from '../types/codex.ts';

export function canAutoRefreshCodexApiKeyUsage(
  account: Pick<CodexAccount, 'frozen'>,
): boolean {
  return !account.frozen;
}

export function selectAutoPollRemoteCodexApiKeyAccounts(
  accounts: readonly CodexAccount[],
  cache: Readonly<Record<string, { summary?: { cockpit?: unknown } } | undefined>>,
): CodexAccount[] {
  return accounts.filter(
    (account) =>
      canAutoRefreshCodexApiKeyUsage(account) &&
      Boolean(cache[account.id]?.summary?.cockpit),
  );
}

export function shouldAutoBackfillDashboardCodexApiUsage(
  account: CodexAccount,
  cachedUsage: unknown,
): boolean {
  return (
    canAutoRefreshCodexApiKeyUsage(account) &&
    isCodexApiKeyAccount(account) &&
    !isCodexNewApiAccount(account) &&
    !cachedUsage
  );
}
