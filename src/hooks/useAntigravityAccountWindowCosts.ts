import { invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
import type { AgQuotaDisplayItem } from '../presentation/platformAccountPresentation';

interface AccountWindows {
  accountId: string;
  items: AgQuotaDisplayItem[];
}

interface AccountWindow {
  accountId: string;
  windowKey: string;
  startAt: number;
}

interface AccountWindowCost extends AccountWindow {
  estimatedCostUsd: number;
}

const HOURS_5 = 5 * 3_600_000;
const WEEK = 7 * 86_400_000;
const WINDOW_KEY = /^(?:(?:gemini|claude):(?:5h|weekly)|carbon:weekly)$/;

export function isAntigravityAccountCostWindow(item: AgQuotaDisplayItem) {
  return WINDOW_KEY.test(item.key);
}

function windowStart(item: AgQuotaDisplayItem, now: number): number | undefined {
  const length = item.key.endsWith(':5h') ? HOURS_5 : WEEK;
  const reset = Date.parse(item.resetTime);
  if (!Number.isFinite(reset) || reset > now + length || reset <= now - length) return;
  return reset > now ? reset - length : reset;
}

export function useAntigravityAccountWindowCosts(enabled: boolean, accounts: AccountWindows[]) {
  const inputs = useRef(accounts);
  inputs.current = accounts;
  const [costs, setCosts] = useState<AccountWindowCost[]>([]);
  const hasWindows = enabled && accounts.some(({ items }) => items.some(isAntigravityAccountCostWindow));

  useEffect(() => {
    if (!hasWindows) return;
    let disposed = false;
    let running = false;
    const refresh = async () => {
      if (disposed || running || document.visibilityState === 'hidden') return;
      const now = Date.now();
      const windows = inputs.current.flatMap(({ accountId, items }) => items.flatMap((item) => {
        if (!isAntigravityAccountCostWindow(item)) return [];
        const startAt = windowStart(item, now);
        return startAt === undefined ? [] : [{ accountId, windowKey: item.key, startAt }];
      }));
      if (!windows.length) return;
      running = true;
      try {
        const next = await invoke<AccountWindowCost[]>('antigravity_query_account_window_costs', { windows });
        if (!disposed) setCosts(next);
      } catch (error) {
        console.warn('[Antigravity Account Usage] Refresh failed', error);
      } finally {
        running = false;
      }
    };
    void refresh();
    const timer = window.setInterval(refresh, 30_000);
    document.addEventListener('visibilitychange', refresh);
    return () => {
      disposed = true;
      window.clearInterval(timer);
      document.removeEventListener('visibilitychange', refresh);
    };
  }, [hasWindows]);

  const costByKey = new Map(costs.map((row) => [JSON.stringify([row.accountId, row.windowKey, row.startAt]), row.estimatedCostUsd]));
  const now = Date.now();
  return (accountId: string, item: AgQuotaDisplayItem) => enabled
    ? costByKey.get(JSON.stringify([accountId, item.key, windowStart(item, now)]))
    : undefined;
}
