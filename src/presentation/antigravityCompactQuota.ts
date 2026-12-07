import type { DisplayGroup } from '../services/groupService';
import type { Account } from '../types/account';
import quotaWindows from '../utils/antigravityQuotaWindows.json';
import {
  getAntigravityModelQuotaDisplayItems,
  getAntigravityQuotaDisplayItems,
  type AgQuotaDisplayItem,
} from './platformAccountPresentation';

export function buildAntigravityCompactQuotas(accounts: Account[], displayGroups: DisplayGroup[]) {
  const groupsByName = new Map(displayGroups.map(group => [group.name, group]));
  const groupsByModel = new Map(displayGroups.flatMap(group => group.models.map(id => [id, group] as const)));
  const groupsByWindow = new Map(quotaWindows.map(({ id, model }) => [
    id, groupsByName.get(model) ?? { id: `family:${model}`, name: model },
  ]));
  const legend = new Map<string, string>();
  const byAccount = new Map<string, Map<string, AgQuotaDisplayItem[]>>();

  for (const account of accounts) {
    const groups = new Map<string, AgQuotaDisplayItem[]>();
    byAccount.set(account.id, groups);
    const windows = getAntigravityQuotaDisplayItems(account, displayGroups, { inferLegacyWindows: false });
    const items = windows.length ? windows : getAntigravityModelQuotaDisplayItems(account);
    for (const item of items) {
      // Keep saved preferences for known display groups. New pools share one toggle across windows.
      const group = item.summaryGroup
        ? { id: `pool:${item.summaryGroup.id}`, name: item.summaryGroup.name }
        : groupsByWindow.get(item.key) ?? groupsByModel.get(item.key) ?? { id: `model:${item.key}`, name: item.label };
      legend.set(group.id, group.name);
      const entries = groups.get(group.id);
      if (entries) {
        entries.push(item);
      } else {
        groups.set(group.id, [item]);
      }
    }
  }
  return { byAccount, legend };
}
