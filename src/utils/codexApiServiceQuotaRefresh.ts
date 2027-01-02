import { supportsCodexQuotaRefresh } from './codexAutoRefreshPlanScope';
import type { CodexAccount } from '../types/codex';
import { codexApiServiceAcpSource } from './codexApiServiceAccountView';

export async function refreshCodexApiServiceQuotas(
  memberIds: readonly string[],
  accounts: readonly CodexAccount[],
  refresh: {
    codex: (ids: string[]) => Promise<number>;
    antigravity: (id: string) => Promise<void>;
    workbuddyCli: (id: string) => Promise<boolean>;
  },
) {
  const byId = new Map(accounts.map(account => [account.id, account]));
  const codexIds: string[] = [];
  const sources = [];
  for (const id of new Set(memberIds)) {
    const source = codexApiServiceAcpSource(id);
    if (source) {
      sources.push(source);
      continue;
    }
    const account = byId.get(id);
    if (account && supportsCodexQuotaRefresh(account)) codexIds.push(id);
  }

  const total = codexIds.length + sources.length;
  let success = 0;
  let firstError: unknown;
  if (codexIds.length) {
    try {
      success = await refresh.codex(codexIds);
    } catch (error) {
      firstError = error;
    }
  }
  // Keep the existing five-account batch limit, including mixed-platform pools.
  const pending = sources.values();
  await Promise.all(Array.from({ length: Math.min(5, sources.length) }, async () => {
    for (const source of pending) {
      try {
        if (source.platform === 'workbuddy') {
          if (await refresh.workbuddyCli(source.id)) success++;
          continue;
        }
        await refresh.antigravity(source.id);
        success++;
      } catch (error) {
        firstError ??= error;
      }
    }
  }));
  if (!success && firstError != null) throw firstError;
  return { success, total };
}
