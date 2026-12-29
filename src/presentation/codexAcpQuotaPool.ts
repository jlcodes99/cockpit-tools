import type { Account } from '../types/account';
import type { WorkbuddyAccount } from '../types/workbuddy';
import type { CodexLocalAccessCollection } from '../types/codexLocalAccess';
import { isCodexApiServiceAcpMember } from '../utils/codexApiServiceAccountView';
import { summarizeCodexQuotaPool } from '../utils/codexQuotaPool';
import { getWorkbuddyCredits } from '../utils/workbuddyCredits';
import {
  formatAntigravityAvailableCredits,
  getAntigravityModelQuotaDisplayItems,
  getAntigravityQuotaDisplayItems,
} from './platformAccountPresentation';

export interface AcpQuotaPool {
  platform: 'antigravity' | 'workbuddy';
  count: number;
  credits: number | null;
  reported: number;
  windows: { key: string; label: string; percentage: number; aggregate: 'total' | 'average'; count: number }[];
}

export function serviceQuotaPools(
  collection: Pick<CodexLocalAccessCollection, 'accountIds' | 'pausedAccountIds'> | null,
  context: NonNullable<Parameters<typeof summarizeCodexQuotaPool>[1]>,
  antigravity: readonly Account[],
  workbuddy: readonly WorkbuddyAccount[],
) {
  // ACP picker rows use the API-key shape, but their balances live on the platform accounts.
  const ids = new Set(collection?.accountIds);
  const codexMembers = context.sourceAccounts.filter(({ id }) => ids.has(id) && !isCodexApiServiceAcpMember(id));
  return {
    ...summarizeCodexQuotaPool(codexMembers, context),
    codexMembers,
    platforms: acpQuotaPools(collection, antigravity, workbuddy),
  };
}

export function acpQuotaPools(
  collection: Pick<CodexLocalAccessCollection, 'accountIds' | 'pausedAccountIds'> | null,
  antigravity: readonly Account[],
  workbuddy: readonly WorkbuddyAccount[],
): AcpQuotaPool[] {
  const ids = new Set(collection?.accountIds);
  for (const id of collection?.pausedAccountIds ?? []) ids.delete(id);
  const results: AcpQuotaPool[] = [];
  for (const platform of ['antigravity', 'workbuddy'] as const) {
    const prefix = platform + '-oauth:';
    const count = [...ids].filter(id => id.startsWith(prefix)).length;
    if (!count) continue;
    const credits: number[] = [];
    const windows = new Map<string, { label: string; sum: number; count: number }>();
    if (platform === 'workbuddy') {
      for (const account of workbuddy) {
        if (!ids.has(prefix + account.id) || account.quota_query_last_error) continue;
        const { left } = getWorkbuddyCredits(account);
        if (left !== null) credits.push(left);
      }
    } else {
      for (const account of antigravity) {
        if (!ids.has(prefix + account.id) || account.disabled || account.pending_oauth || account.quota?.quota_data_stale) continue;
        const amount = formatAntigravityAvailableCredits(account);
        if (amount) credits.push(Number(amount));
        const summary = getAntigravityQuotaDisplayItems(account, [], { inferLegacyWindows: false });
        for (const item of summary.length ? summary : getAntigravityModelQuotaDisplayItems(account)) {
          if (item.stale || !Number.isFinite(item.percentage)) continue;
          const value = windows.get(item.key) ?? { label: item.label, sum: 0, count: 0 };
          value.sum += item.percentage;
          value.count++;
          windows.set(item.key, value);
        }
      }
    }
    results.push({
      platform, count, reported: credits.length,
      credits: credits.length ? credits.reduce((sum, n) => sum + n, 0) : null,
      windows: [...windows].map(([key, item]) => {
        const fiveHour = key.endsWith(':5h');
        return {
          key, label: item.label, count: item.count,
          aggregate: fiveHour ? 'total' : 'average',
          percentage: Math.round(fiveHour ? item.sum : item.sum / item.count),
        };
      }),
    });
  }
  return results;
}
