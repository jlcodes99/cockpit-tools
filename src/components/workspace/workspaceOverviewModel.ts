import type { PlatformId } from '../../types/platform';
import type { UnifiedQuotaMetric } from '../../presentation/platformAccountPresentation';
import type { WorkspaceAccount } from './workspaceAccountModel';

// Keep the current platform on the row even when picked from the dropdown.
// Other platforms form an ordered prefix so resizing never shuffles shortcuts.
export function platformStripLimit(widths: readonly number[], active: number, available: number, gap: number) {
  let used = widths[active];
  for (let index = 0; index < widths.length; index++) {
    if (index === active) continue;
    used += gap + widths[index];
    if (used > available) return index;
  }
  return widths.length;
}

interface FocusGroup {
  id: PlatformId;
  count: number;
  current?: WorkspaceAccount;
  serviceCurrent?: boolean;
  candidates: WorkspaceAccount[];
}

// Preserve the user's platform order, and the provider's own recommendation.
// The home page only renders the first few shortcuts, never every account's full controls.
export function workspaceOverview(
  accounts: readonly WorkspaceAccount[], order: PlatformId[], focus: PlatformId | '',
  hidden: ReadonlySet<PlatformId> = new Set(), codexServiceCurrent = false,
) {
  const groups = new Map<PlatformId, FocusGroup>();
  // A service binding is a current destination, never an account or quota source.
  if (codexServiceCurrent && !hidden.has('codex')) {
    groups.set('codex', { id: 'codex', count: 0, serviceCurrent: true, candidates: [] });
  }
  let attention = 0;
  for (const row of accounts) {
    const id = row.platformId;
    if (hidden.has(id)) continue;
    let group = groups.get(id);
    if (!group) {
      group = { id, count: 0, candidates: [] };
      groups.set(id, group);
    }
    const account = group.serviceCurrent && row.current ? { ...row, current: false } : row;
    group.count++;
    if (account.issue) attention++;
    if (account.current) group.current = account;
    else if (account.recommended) {
      group.candidates.unshift(account);
      if (group.candidates.length > 5) group.candidates.pop();
    } else if (group.candidates.length < 5) group.candidates.push(account);
  }
  const ids = [...new Set([...order, ...groups.keys()])].filter(id => groups.has(id));
  const current = ids.flatMap(id => groups.get(id)?.current ?? []);
  const firstCurrent = ids.find(id => groups.get(id)?.current || groups.get(id)?.serviceCurrent);
  const active = (focus && groups.get(focus)) || groups.get(firstCurrent ?? ids[0]);
  return { ids, active, current, attention };
}

// Only these providers report window resets in resetAt. Several others use the
// same field for a subscription expiry or the date a resource stops being valid.
const quotaWindows = new Set<PlatformId>([
  'codex', 'antigravity', 'antigravity_ide', 'claude_manager', 'github-copilot', 'windsurf', 'grok',
]);

export function quotaResetMs(id: PlatformId, source: PlatformId | undefined, metric: UnifiedQuotaMetric) {
  // Linked rows use their source platform's timestamp semantics.
  if (!quotaWindows.has(id) || (source && !quotaWindows.has(source))) return null;
  const value = metric.resetAt;
  if (!value || metric.key === 'new_api_quota' || metric.key === 'balance') return null;
  const numeric = typeof value === 'number' || /^\d+$/.test(value);
  const raw = numeric ? Number(value) : Date.parse(value);
  const time = numeric && raw < 1e12 ? raw * 1000 : raw;
  return Number.isFinite(time) && time > 0 && time <= 8.64e15 ? time : null;
}

export function workspaceResets(current: readonly WorkspaceAccount[], now: number) {
  const events: { id: PlatformId; metric: UnifiedQuotaMetric; time: number }[] = [];
  for (const account of current) {
    const id = account.platformId;
    if (!quotaWindows.has(id)) continue;
    const info = account.present();
    for (const metric of info.quotaItems) {
      const time = quotaResetMs(id, info.planPlatform, metric);
      if (time !== null && time > now) events.push({ id, metric, time });
    }
  }
  return events.sort((a, b) => a.time - b.time).slice(0, 5);
}

export function workspaceGaugePercent(metric: UnifiedQuotaMetric) {
  const value = metric.progressPercent ?? metric.percentage;
  // A price, balance, unavailable value or an unlimited plan is not a percentage.
  if (metric.showProgress === false || !Number.isFinite(value)
    || !/^\s*\d+(?:[.,]\d+)?\s*[%％]\s*$/.test(metric.valueText)) return null;
  return Math.min(100, Math.max(0, value));
}
