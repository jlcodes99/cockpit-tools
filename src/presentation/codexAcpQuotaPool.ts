import type { Account } from '../types/account';
import type { WorkbuddyAccount } from '../types/workbuddy';
import type { CodexLocalAccessCollection } from '../types/codexLocalAccess';
import { isCodexApiServiceAcpMember } from '../utils/codexApiServiceAccountView';
import { summarizeCodexQuotaPool } from '../utils/codexQuotaPool';
import { getWorkbuddyCredits } from '../utils/workbuddyCredits';
import { workbuddyNeedsReauthorization } from '../utils/workbuddyAuth';
import { parseDateTimeToEpoch } from '../utils/codebuddy-suite/parser';
import { currentWorkbuddyCliBalance, type WorkbuddyCliMembers } from '../utils/workbuddyCliQuota';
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
  /** In CLI mode the primary values above are CLI-only. Never add the two readings. */
  desktop?: { credits: number | null; reported: number };
  windows: { key: string; label: string; percentage: number; aggregate: 'total' | 'average'; count: number }[];
}

export function serviceQuotaPools(
  collection: Pick<CodexLocalAccessCollection, 'accountIds' | 'pausedAccountIds'> | null,
  context: NonNullable<Parameters<typeof summarizeCodexQuotaPool>[1]>,
  antigravity: readonly Account[],
  workbuddy: readonly WorkbuddyAccount[],
  cli?: WorkbuddyCliMembers,
) {
  // ACP picker rows use the API-key shape, but their balances live on the platform accounts.
  const ids = new Set(collection?.accountIds);
  const codexMembers = context.sourceAccounts.filter(({ id }) => ids.has(id) && !isCodexApiServiceAcpMember(id));
  return {
    ...summarizeCodexQuotaPool(codexMembers, context),
    codexMembers,
    platforms: acpQuotaPools(collection, antigravity, workbuddy, cli),
  };
}

export function acpQuotaPools(
  collection: Pick<CodexLocalAccessCollection, 'accountIds' | 'pausedAccountIds'> | null,
  antigravity: readonly Account[],
  workbuddy: readonly WorkbuddyAccount[],
  cli?: WorkbuddyCliMembers,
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
    let desktop: AcpQuotaPool['desktop'];
    if (platform === 'workbuddy') {
      const accounts = new Map(workbuddy.map(account => [prefix + account.id, account]));
      const desktopCredits: number[] = [];
      for (const id of ids) {
        if (!id.startsWith(prefix)) continue;
        const member = cli?.get(id);
        if (member?.inPool) {
          const left = currentWorkbuddyCliBalance(member);
          if (left != null) credits.push(left);
        }
        const account = accounts.get(id);
        if (!account || account.quota_query_last_error) continue;
        if (cli) {
          const expiry = parseDateTimeToEpoch(account.expires_at);
          if (workbuddyNeedsReauthorization(account) || account.enterprise_id?.trim() ||
              (!account.refresh_token && expiry != null && expiry <= Date.now())) continue;
        }
        const { left } = getWorkbuddyCredits(account);
        if (left != null && Number.isFinite(left) && left >= 0) desktopCredits.push(left);
      }
      if (cli) {
        desktop = {
          credits: desktopCredits.length ? desktopCredits.reduce((sum, n) => sum + n, 0) : null,
          reported: desktopCredits.length,
        };
      } else {
        credits.push(...desktopCredits);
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
      platform, count, reported: credits.length, ...(desktop && { desktop }),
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
