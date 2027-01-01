import type { ReactNode } from 'react';
import { ALL_PLATFORM_IDS, isAccountPlatform, type PlatformId } from '../../types/platform';
import { isTraeSuitePlatform, normalizeDashboardCardPlatformId } from '../../pages/dashboardAccountHelpers';
import type { UnifiedAccountPresentation } from '../../presentation/platformAccountPresentation';
import { normalizeTimestamp } from '../../utils/dataExtract';
import { workspaceQuery } from './workspaceNavigation';

export type WorkspaceFilter = 'all' | 'current' | 'recommended' | 'attention';
export type WorkspaceIssue = 'authorization' | 'verification' | 'quotaError' | 'restricted';

export function workspaceReadSource(platform: PlatformId): PlatformId {
  return isTraeSuitePlatform(platform) ? 'trae' : normalizeDashboardCardPlatformId(platform);
}

// Trae editions share a read, and the two Antigravity launch targets share an account list.
export function workspaceReadScope(platform: PlatformId | '', hidden: ReadonlySet<PlatformId>) {
  const ids = platform ? [platform] : ALL_PLATFORM_IDS;
  return new Set(ids.filter(id => isAccountPlatform(id) && !hidden.has(id)).map(workspaceReadSource));
}

export interface WorkspaceAccount {
  id: string;
  platformId: PlatformId;
  current: boolean;
  createdAt?: number;
  lastUsed?: number;
  recommended: boolean;
  issue?: WorkspaceIssue;
  tags: readonly string[];
  keywords: () => (string | undefined)[];
  present: () => UnifiedAccountPresentation;
  render: () => ReactNode;
}

interface AccountSource {
  id: string;
  email?: string | null;
  name?: unknown;
  created_at?: number | null;
  last_used?: number | null;
  last_used_at?: number | null;
  tags?: readonly string[] | null;
  quota_error?: unknown;
  quota_query_last_error?: string | null;
  pending_oauth?: boolean;
  requires_reauth?: boolean;
  needs_reauth?: boolean;
}

interface Presentation<T> {
  current: string | null | undefined;
  recommended?: { id: string } | null;
  name?: (account: T) => string | null | undefined;
  issue?: (account: T) => WorkspaceIssue | undefined;
  present: (account: T) => UnifiedAccountPresentation;
}

/** Keep the expensive provider-specific quota projection off the search path. */
export function accountRows<T extends AccountSource>(
  platformId: PlatformId,
  accounts: readonly T[],
  render: (account: T) => ReactNode,
  options: Presentation<T>,
): WorkspaceAccount[] {
  const activeId = options.current?.trim();
  return accounts.map(account => {
    const current = !!activeId && account.id === activeId;
    const tags = account.tags ?? [];
    return {
      id: account.id,
      platformId,
      current,
      createdAt: normalizeTimestamp(account.created_at) ?? undefined,
      lastUsed: normalizeTimestamp(account.last_used ?? account.last_used_at) ?? undefined,
      recommended: !current && account.id === options.recommended?.id,
      issue: options.issue?.(account) ?? accountIssue(account),
      tags,
      keywords: () => [account.email ?? undefined, options.name?.(account) ?? (typeof account.name === 'string' ? account.name : undefined), ...tags],
      present: () => options.present(account),
      render: () => render(account),
    };
  });
}

function accountIssue(account: AccountSource): WorkspaceIssue | undefined {
  if (account.pending_oauth || account.requires_reauth || account.needs_reauth) return 'authorization';
  if (account.quota_error || account.quota_query_last_error?.trim()) return 'quotaError';
  return undefined;
}

// Provider error messages sometimes repeat the identity in otherwise useful diagnostic text.
export function workspaceMessage(text: string, mask: (value: string) => string) {
  if (!text.includes('@')) return text;
  return text.replace(/[\w.+%-]+@(?:[\w-]+\.)+[\w-]+/g, email => mask(email));
}

export function workspaceAccountKey(row: Pick<WorkspaceAccount, 'platformId' | 'id'>) {
  return `${row.platformId}:${row.id}`;
}

export function workspaceTagCounts(rows: readonly WorkspaceAccount[], platform: string) {
  const tags = new Map<string, number>();
  for (const row of rows) {
    if (platform && row.platformId !== platform) continue;
    for (const tag of new Set(row.tags)) {
      if (tag) tags.set(tag, (tags.get(tag) ?? 0) + 1);
    }
  }
  return tags;
}

export function filterWorkspaceAccounts(
  accounts: readonly WorkspaceAccount[],
  labels: ReadonlyMap<PlatformId, string>,
  platform: string,
  filter: WorkspaceFilter,
  query: string,
  tag = '',
  sort = 'default',
  order: readonly string[] = [],
) {
  const counts = { all: 0, current: 0, recommended: 0, attention: 0 };
  const items: WorkspaceAccount[] = [];
  const matches = query.trim() ? workspaceQuery(query) : null;
  for (const account of accounts) {
    if (platform && account.platformId !== platform) continue;
    if (tag && !account.tags.includes(tag)) continue;
    if (matches && !matches([labels.get(account.platformId), account.platformId, ...account.keywords()])) continue;
    counts.all++;
    if (account.current) counts.current++;
    if (account.recommended) counts.recommended++;
    if (account.issue) counts.attention++;
    if (filter === 'attention' ? !account.issue : filter !== 'all' && !account[filter]) continue;
    items.push(account);
  }
  // The dashboard supplies platform order. Every explicit order may put an
  // inactive account first, including across platforms with identical IDs.
  switch (sort) {
    case 'platform':
      break;
    case 'created':
      items.sort((a, b) => (b.createdAt ?? 0) - (a.createdAt ?? 0));
      break;
    case 'recent':
      items.sort((a, b) => (b.lastUsed ?? 0) - (a.lastUsed ?? 0));
      break;
    case 'name': {
      const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
      const names = new Map(items.map(row => {
        const [email, name] = row.keywords();
        return [row, name?.trim() || email?.trim() || row.id];
      }));
      items.sort((a, b) => collator.compare(names.get(a)!, names.get(b)!));
      break;
    }
    case 'custom': {
      const ranks = new Map(order.map((key, index) => [key, index]));
      const rank = (row: WorkspaceAccount) => ranks.get(workspaceAccountKey(row)) ?? order.length;
      items.sort((a, b) => rank(a) - rank(b));
      break;
    }
    default:
      items.sort((a, b) => Number(b.current) - Number(a.current));
  }
  return { counts, items };
}

export function selectedWorkspaceAccount(rows: readonly WorkspaceAccount[], key: string | null) {
  return key === null ? undefined : rows.find(account => workspaceAccountKey(account) === key);
}

// The account list can arrive first. Its order is not evidence of which account the client uses.
export function confirmedCurrent<T extends { id: string }>(
  accounts: readonly T[], currentId?: string | null, current?: T | null,
): T | null {
  const id = currentId?.trim();
  if (!id) return null;
  return accounts.find(item => item.id === id) ?? (current?.id === id ? current : null);
}
