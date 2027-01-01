import { getCodexAccountAlias } from '../../../utils/codexAccountAlias';
import type { CodexAccountGroup } from '../../../services/codexAccountGroupService';
import { getCodexPlanBadgePresentation, getCodexQuotaClass, getCodexQuotaWindows, isCodexApiKeyAccount, isCodexWebSessionAccount, type CodexAccount } from '../../../types/codex.ts';
import { CODEX_PELICAN_MAX_CONCURRENCY } from '../../../types/codexPelican.ts';

export function eligiblePelicanAccounts(accounts: CodexAccount[]) {
  return accounts.filter(account => !isCodexApiKeyAccount(account) && !isCodexWebSessionAccount(account));
}

export function parsePelicanConcurrency(value: string): number | null {
  if (!/^\d+$/.test(value.trim())) return null;
  const parsed = Number(value);
  return Number.isInteger(parsed) && parsed >= 1 && parsed <= CODEX_PELICAN_MAX_CONCURRENCY ? parsed : null;
}

export function defaultPelicanConcurrency(accountCount: number): number {
  return Math.min(CODEX_PELICAN_MAX_CONCURRENCY, Math.max(1, Math.floor(accountCount)));
}

export function pelicanAccountContext(
  account: Pick<CodexAccount, 'account_name' | 'organization_id' | 'account_id'> | undefined,
  accountId: string,
  email: string,
): string[] {
  const name = account?.account_name?.trim();
  const scope = account?.organization_id?.trim() || account?.account_id?.trim() || accountId.trim();
  return [...new Set([name, scope].filter((value): value is string => Boolean(value && value !== email)))];
}

/** Pro uses the same tier names as overview; other backend plan values stay verbatim. */
export function pelicanAccountSummary(account: CodexAccount) {
  const badge = getCodexPlanBadgePresentation(account, { preserveRawNonProLabel: true });
  return {
    plan: account.plan_type?.trim() || account.auth_file_plan_type?.trim() ? badge.label : null,
    planClass: badge.className,
    windows: getCodexQuotaWindows(account.quota).map((window) => {
      const raw = window.id === 'primary' ? account.quota?.hourly_percentage : account.quota?.weekly_percentage;
      const known = typeof raw === 'number' && Number.isFinite(raw);
      return { ...window, percentage: known ? window.percentage : null,
        quotaClass: known ? getCodexQuotaClass(window.percentage) : 'unknown' };
    }),
  };
}

export function pelicanAccountRows(
  accounts: readonly CodexAccount[], groups: readonly CodexAccountGroup[], mask: (value: string) => string,
) {
  const memberships = new Map<string, CodexAccountGroup[]>();
  for (const group of groups) {
    for (const id of new Set(group.accountIds)) {
      const rows = memberships.get(id) ?? [];
      rows.push(group);
      memberships.set(id, rows);
    }
  }
  return accounts.map(account => {
    const alias = getCodexAccountAlias(account);
    const email = account.email || account.id;
    const owned = memberships.get(account.id) ?? [];
    const name = mask(alias || email);
    const context = [
      ...(alias && alias !== email ? [email] : []),
      ...pelicanAccountContext(account, account.id, email),
    ].map(mask);
    const tags = [...new Set(account.tags?.map(tag => tag.trim()).filter(Boolean))];
    const details = [...owned.map(group => mask(group.name)), ...tags.map(tag => '#' + mask(tag))];
    if (account.account_note?.trim()) details.push(mask(account.account_note.trim()));
    return {
      account, name, context, details, tags,
      groups: owned.map(group => group.id),
      disabledRefresh: owned.some(group => group.quotaAutoRefreshMinutes === -1),
      search: [name, ...context, ...details].join(' ').toLowerCase(),
    };
  });
}

export function filterPelicanAccounts(
  rows: ReturnType<typeof pelicanAccountRows>, search: string, groupId: string, tag: string,
) {
  const query = search.trim().toLowerCase();
  return rows.filter(row => (!query || row.search.includes(query)) && (!tag || row.tags.includes(tag))
    && (!groupId || (groupId === '__ungrouped__' ? !row.groups.length : row.groups.includes(groupId))));
}

export function togglePelicanVisible(previous: ReadonlySet<string>, ids: readonly string[]) {
  const next = new Set(previous);
  const remove = ids.every(id => previous.has(id));
  for (const id of ids) {
    if (remove) next.delete(id);
    else next.add(id);
  }
  return next;
}
