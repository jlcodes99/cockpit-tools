import type { WorkbuddyAccount } from '../types/codebuddy-suite';
import { getAccountDisplayEmail } from './codebuddy-suite/quota-model';
import { getAccountQuotaUpdatedAtMs } from './codebuddy-suite/parser';
import { compareCurrentAccountFirst } from './currentAccountSort';
import { getWorkbuddyCredits } from './workbuddyCredits';

export function workbuddySortValue(account: WorkbuddyAccount, field: string) {
  switch (field) {
    case 'name': return getAccountDisplayEmail(account);
    case 'created_at': return account.created_at;
    case 'switched': return account.last_switched_at && account.last_switched_at > 0 ? account.last_switched_at : null;
    case 'refreshed': return getAccountQuotaUpdatedAtMs(account);
  }
  if (account.enterprise_id) return null;
  const credits = getWorkbuddyCredits(account);
  if (field === 'credits') return credits.left;
  return credits.groups.find(group => group.kind === field)?.left ?? null;
}

export function sortWorkbuddyAccounts(
  accounts: WorkbuddyAccount[], field: string, direction: 'asc' | 'desc',
  currentId: string | null | undefined, order: string[],
) {
  if (field === 'custom') {
    const ranks = new Map(order.map((id, index) => [id, index]));
    return [...accounts].sort((a, b) =>
      (ranks.get(a.id) ?? order.length) - (ranks.get(b.id) ?? order.length)
      || b.created_at - a.created_at);
  }

  // Read each account's billing data once, outside the comparator.
  const rows = accounts.map(account => ({ account, value: workbuddySortValue(account, field) }));
  const collator = field === 'name' ? new Intl.Collator(undefined, { numeric: true }) : null;
  rows.sort((a, b) => {
    if (field === 'created_at') {
      const current = compareCurrentAccountFirst(a.account.id, b.account.id, currentId);
      if (current) return current;
    }
    if (a.value == null || b.value == null) return Number(a.value == null) - Number(b.value == null);
    const diff = collator ? collator.compare(String(a.value), String(b.value)) : Number(a.value) - Number(b.value);
    return direction === 'asc' ? diff : -diff;
  });
  return rows.map(row => row.account);
}

// A drag within a filtered page only changes the slots occupied by visible accounts.
export function moveWorkbuddyAccount(order: string[], visible: string[], source: string, target: string) {
  const ids = new Set(visible);
  const subset = order.filter(id => ids.has(id));
  const from = subset.indexOf(source);
  const to = subset.indexOf(target);
  if (from < 0 || to < 0 || from === to) return order;
  subset.splice(from, 1);
  subset.splice(to, 0, source);
  let index = 0;
  return order.map(id => ids.has(id) ? subset[index++] : id);
}
