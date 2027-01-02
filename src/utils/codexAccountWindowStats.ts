import type { CodexApiKeyUsageState } from '../services/codexApiKeyUsageRefreshService';
import { getCodexQuotaWindows, isCodexApiKeyAccount, isCodexChatgptPlanAccount, type CodexAccount } from '../types/codex';
import type { CodexLocalAccessAccountWindowQuery, CodexLocalAccessAccountWindowStats } from '../types/codexLocalAccess';
import { buildCodexAccountWindowStatQueries, CODEX_WINDOW_FALLBACK_MINUTES, type CodexWindowStats } from './codexWindowStats';

type Window = {
  id: string; resetTime: number | null; windowMinutes: number | null;
  sampleAt?: number | null; remainingPercent?: number | null;
};
export interface CodexAccountWindowStatsScope {
  key: string;
  nowSeconds: number;
  accounts: { id: string; windows: Window[] }[];
}
export interface CodexAccountWindowStatsSnapshot {
  scope: string | null;
  sourceScope: CodexAccountWindowStatsScope | null;
  ready: boolean;
  byAccountId: Record<string, Partial<Record<string, CodexWindowStats>>>;
}
export const EMPTY_CODEX_ACCOUNT_WINDOW_STATS: CodexAccountWindowStatsSnapshot = {
  scope: null, sourceScope: null, ready: false, byAccountId: {},
};

// The API supplies the next reset, not the start. Use the preceding calendar
// month at the same UTC time, clamping the day for shorter months.
function kimiWindows(details: { key: string; value: string }[], now: number, sampleAt: number | null): Window[] {
  return ['interval', 'weekly', 'monthly', 'codeMonthly'].flatMap((id) => {
    const resetTime = Number(details.find((item) => item.key === id + 'ExpiresAt')?.value);
    if (!Number.isFinite(resetTime) || resetTime <= now) return [];
    let windowMinutes: number;
    if (id === 'interval' || id === 'weekly') {
      windowMinutes = id === 'interval' ? CODEX_WINDOW_FALLBACK_MINUTES.primary : CODEX_WINDOW_FALLBACK_MINUTES.secondary;
    } else {
      const start = new Date(resetTime * 1000);
      const day = start.getUTCDate();
      start.setUTCDate(0);
      start.setUTCDate(Math.min(day, start.getUTCDate()));
      windowMinutes = (resetTime * 1000 - start.getTime()) / 60000;
    }
    if (!Number.isFinite(windowMinutes) || resetTime - windowMinutes * 60 > now) return [];
    const raw = details.find((item) => item.key === id + 'RemainingPercent')?.value.trim();
    const percent = raw ? Number(raw) : NaN;
    const remainingPercent = Number.isFinite(percent) && percent >= 0 && percent <= 100 ? percent : null;
    return [{ id, resetTime, windowMinutes, sampleAt, remainingPercent }];
  });
}

/** A quota sample changes the cutoff, even if the window bounds have not moved. */
export function buildCodexAccountWindowStatsScope(
  accounts: readonly CodexAccount[], memberIds: readonly string[], nowSeconds: number,
  usage?: Readonly<Record<string, CodexApiKeyUsageState>>,
): CodexAccountWindowStatsScope | null {
  const byId = new Map(accounts.map((account) => [account.id, account]));
  const finiteOrNull = (value: number | undefined) => typeof value === 'number' && Number.isFinite(value) ? value : null;
  const members = [...new Set(memberIds)].sort().flatMap((id) => {
    const account = byId.get(id);
    if (!account) return [];
    const state = usage?.[id];
    const summary = state?.summary;
    // A failed refresh can retain the last summary and update the attempt timestamp.
    const sampleAt = !state?.unavailable && !state?.error ? state?.updatedAt ?? null : null;
    // Each official window carries the time its percentage was observed
    // (Unix seconds); partial gateway updates advance only the windows
    // they contained. API key and ChatGPT plan accounts display quota
    // from another source, so their estimate stays hidden. Without an
    // observation time the estimate also stays hidden instead of
    // dividing live cost by a stale percentage.
    const ownQuota = !isCodexApiKeyAccount(account) && !isCodexChatgptPlanAccount(account);
    const sampleAtFor = (observedAt: number | null) => ownQuota
      && typeof observedAt === 'number' && Number.isSafeInteger(observedAt) && observedAt > 0
      ? observedAt * 1000 : null;
    const windows: Window[] = summary?.mode === 'token_plan' && summary.planName === 'Kimi Code'
      ? kimiWindows(summary.details ?? [], nowSeconds, sampleAt)
      : getCodexQuotaWindows(account.quota)
      .filter((window) => window.id === 'primary' || window.id === 'secondary')
      .map((window) => ({
        id: window.id, resetTime: finiteOrNull(window.resetTime),
        windowMinutes: finiteOrNull(window.windowMinutes),
        sampleAt: sampleAtFor(window.observedAt), remainingPercent: window.remainingPercent,
      }));
    return windows.length ? [{ id, windows }] : [];
  });
  if (!members.length) return null;
  // A reset crossing changes startAt even when the server has not sent its next quota snapshot.
  const key = JSON.stringify(members.map((account) => [account.id, account.windows.map((window) => [
    window.id, window.resetTime, window.windowMinutes, window.sampleAt, window.remainingPercent,
    window.resetTime !== null && window.resetTime <= nowSeconds,
  ])]));
  return { key, nowSeconds, accounts: members };
}

/** Keep confirmed counters during reset-time corrections, but never across a quota reset. */
export function retainCodexAccountWindowStats(
  snapshot: CodexAccountWindowStatsSnapshot, next: CodexAccountWindowStatsScope | null,
): CodexAccountWindowStatsSnapshot {
  if (!next || !snapshot.ready || !snapshot.sourceScope) return EMPTY_CODEX_ACCOUNT_WINDOW_STATS;
  if (snapshot.scope === next.key && snapshot.sourceScope.key === next.key) return snapshot;
  const previous = new Map(snapshot.sourceScope.accounts.map((account) => [account.id, account.windows]));
  const byAccountId: CodexAccountWindowStatsSnapshot['byAccountId'] = {};
  const duration = (window: Window) => Math.max(1, Math.round((window.windowMinutes !== null && window.windowMinutes > 0
    ? window.windowMinutes : CODEX_WINDOW_FALLBACK_MINUTES[window.id as 'primary' | 'secondary']) * 60));
  for (const account of next.accounts) {
    for (const window of account.windows) {
      const id = window.id;
      const stats = snapshot.byAccountId[account.id]?.[id];
      const old = previous.get(account.id)?.find((value) => value.id === id);
      if (!stats || !old || duration(old) !== duration(window)) continue;
      if (old.resetTime === null || window.resetTime === null) {
        if (old.resetTime !== window.resetTime) continue;
      } else {
        const wasReset = old.resetTime <= snapshot.sourceScope.nowSeconds;
        const isReset = window.resetTime <= next.nowSeconds;
        if (wasReset !== isReset) continue;
        if (old.resetTime !== window.resetTime) {
          // Future reset estimates can drift within the same overlapping period.
          // Once the confirmed reset is reached, only a fresh query may supply counters.
          if (wasReset || old.resetTime <= next.nowSeconds ||
              Math.max(old.resetTime - duration(old), window.resetTime - duration(window)) >=
              Math.min(old.resetTime, window.resetTime)) continue;
        }
      }
      // Keep live totals while reading the new sample. Never divide a previous
      // sample's cost by a new percentage or a corrected window start.
      (byAccountId[account.id] ??= {})[id] = window.sampleAt === undefined
        || (old.sampleAt === window.sampleAt && old.remainingPercent === window.remainingPercent
          && old.resetTime === window.resetTime)
        ? stats : { ...stats, sampleAt: null, sampleCostUsd: null };
    }
  }
  return { ...snapshot, scope: next.key, ready: Object.keys(byAccountId).length > 0, byAccountId };
}

/** One native query at a time; bursts keep only the latest scope and one pending refresh. */
export function createCodexAccountWindowStatsReader(options: {
  read: (queries: CodexLocalAccessAccountWindowQuery[]) => Promise<CodexLocalAccessAccountWindowStats[]>;
  onChange: (snapshot: CodexAccountWindowStatsSnapshot) => void;
  onError?: (error: unknown) => void;
  canRead?: () => boolean;
  now?: () => number;
  coalesceMs?: number;
  minRefreshMs?: number;
}) {
  const now = options.now ?? Date.now;
  const coalesceMs = options.coalesceMs ?? 250;
  const minRefreshMs = options.minRefreshMs ?? 5_000;
  let scope: CodexAccountWindowStatsScope | null = null;
  let revision = 0;
  let requested = false;
  let running = false;
  let disposed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastStartedAt = -Infinity;
  let snapshot = EMPTY_CODEX_ACCOUNT_WINDOW_STATS;
  const publish = (next: CodexAccountWindowStatsSnapshot) => { snapshot = next; options.onChange(next); };

  const schedule = () => {
    if (disposed || options.canRead?.() === false || running || timer !== undefined || !requested || !scope) return;
    const wait = Math.max(0, minRefreshMs - (now() - lastStartedAt));
    timer = setTimeout(() => { timer = undefined; void run(); }, Math.max(coalesceMs, wait));
  };
  async function run() {
    if (disposed || options.canRead?.() === false || running || !requested || !scope) return;
    const startedScope = scope;
    const startedRevision = revision;
    requested = false;
    running = true;
    lastStartedAt = now();
    try {
      const queries = startedScope.accounts.flatMap((account) =>
        buildCodexAccountWindowStatQueries(account.id, account.windows, lastStartedAt));
      const rows = await options.read(queries);
      if (disposed || startedRevision !== revision) return;
      const byAccountId: CodexAccountWindowStatsSnapshot['byAccountId'] = {};
      const allowed = new Map(queries.map((query) => [JSON.stringify([query.accountId, query.windowKey]), query]));
      for (const row of rows) {
        const query = allowed.get(JSON.stringify([row.accountId, row.windowKey]));
        if (!query) continue;
        const windows = byAccountId[row.accountId] ??= {};
        windows[row.windowKey] = {
          ...(query.sampleAt !== undefined ? { sampleAt: query.sampleAt, sampleCostUsd: row.sampleCostUsd ?? null } : {}),
          requestCount: row.requestCount, inputTokens: row.inputTokens, cachedInputTokens: row.cachedTokens,
          outputTokens: row.outputTokens, totalTokens: row.totalTokens, estimatedCostUsd: row.estimatedCostUsd,
        };
      }
      publish({ scope: startedScope.key, sourceScope: startedScope, ready: true, byAccountId });
    } catch (error) {
      // A background failure must not replace confirmed values with false zeroes.
      if (!disposed && startedRevision === revision) options.onError?.(error);
    } finally {
      running = false;
      schedule();
    }
  }
  return {
    setScope(next: CodexAccountWindowStatsScope | null) {
      if (disposed) return;
      const changed = scope?.key !== next?.key;
      scope = next;
      if (!changed) return;
      revision++;
      requested = !!next;
      if (timer !== undefined) { clearTimeout(timer); timer = undefined; }
      publish(retainCodexAccountWindowStats(snapshot, next));
      schedule();
    },
    refresh() { if (!disposed && scope) { requested = true; schedule(); } },
    dispose() {
      disposed = true;
      revision++;
      requested = false;
      if (timer !== undefined) clearTimeout(timer);
    },
  };
}
