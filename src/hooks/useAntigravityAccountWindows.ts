import { useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { TFunction } from 'i18next';
import type { Account } from '../types/account';
import { getAntigravityQuotaDisplayItems, type AgQuotaDisplayItem } from '../presentation/platformAccountPresentation';
import windows from '../utils/antigravityQuotaWindows.json';
import { subscribeTauriEvent } from '../utils/tauriEventListener';
import { isMainWindowContentVisible, subscribeMainWindowContentVisibility } from '../utils/mainWindowContentVisibility';

const compact = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 });
const lengths = new Map(windows.map(window => [window.id, (window.weekly ? 168 : 5) * 3_600_000]));
type WindowQuery = { accountId: string; windowKey: string; startAt: number };
export type LocalWindowUsage = WindowQuery & { totalTokens: number; turns: number };
export type LocalWindows = ReadonlyMap<string, LocalWindowUsage>;

export function localWindowQuery(accountId: string, item: AgQuotaDisplayItem, now: number): WindowQuery | null {
  const length = lengths.get(item.key);
  const reset = Date.parse(item.resetTime);
  if (!length || item.stale || !Number.isFinite(reset) || reset <= now || reset - length > now) return null;
  return { accountId, windowKey: item.key, startAt: reset - length };
}

function knownUsage(row: LocalWindowUsage | undefined): row is LocalWindowUsage {
  return !!row && Number.isSafeInteger(row.totalTokens) && row.totalTokens >= 0 && row.turns > 0;
}

// Each turn belongs to one model family but can occur in both its 5h and weekly windows.
export function localUsageSummary(usage: LocalWindows, t: TFunction) {
  const weekly = t('common.quota.weeklyWindow');
  const badge = t('antigravityTokenUsage.summary.badge');
  const turns = t('antigravityTokenUsage.summary.turns');
  const rows = windows.flatMap(({ id, model, weekly: isWeekly }) => {
    const row = usage.get(id);
    if (!knownUsage(row)) return [];
    const label = `${model} · ${isWeekly ? weekly : '5h'}`;
    const value = `${row.totalTokens.toLocaleString()} · ${turns} ${row.turns.toLocaleString()}`;
    return [{ id, label, value, isWeekly, tokens: row.totalTokens }];
  });
  if (!rows.length) return null;
  const hasWeekly = rows.some(row => row.isWeekly);
  const total = rows.reduce((sum, row) => row.isWeekly === hasWeekly ? sum + row.tokens : sum, 0);
  const period = hasWeekly ? weekly : '5h';
  const heading = `${badge} · ${period} · ${total.toLocaleString()}`;
  return {
    label: hasWeekly ? badge : `${badge} · 5h`,
    value: compact.format(total),
    heading,
    rows,
    title: [heading, ...rows.map(row => `${row.label} · ${row.value}`)].join('\n'),
  };
}

export function localWindowLabel(item: AgQuotaDisplayItem, usage: LocalWindows | undefined, t: TFunction) {
  const row = usage?.get(item.key);
  if (!knownUsage(row) || item.stale
    || Date.parse(item.resetTime) !== row.startAt + (lengths.get(item.key) ?? 0)) return null;
  const badge = t('antigravityTokenUsage.summary.badge');
  return {
    title: [badge + ' ' + row.totalTokens.toLocaleString(),
      t('antigravityTokenUsage.summary.turns') + ' ' + row.turns.toLocaleString()].join(' · '),
  };
}

export function antigravityWindowScope(accounts: readonly Account[], now: number) {
  const queries: WindowQuery[] = [];
  for (const account of accounts) {
    for (const item of getAntigravityQuotaDisplayItems(account, [], { inferLegacyWindows: false, nowMs: now })) {
      const query = localWindowQuery(account.id, item, now);
      if (query) queries.push(query);
    }
  }
  return queries;
}

export function useAntigravityAccountWindows(accounts: readonly Account[], now: number) {
  const signature = useMemo(() => JSON.stringify(antigravityWindowScope(accounts, now)), [accounts, now]);
  const [snapshot, setSnapshot] = useState<{ signature: string; results: Map<string, LocalWindows> }>();
  const inFlight = useRef<Promise<void> | null>(null);
  useEffect(() => {
    const queries = JSON.parse(signature) as WindowQuery[];
    if (!queries.length) return;
    let disposed = false;
    let queued = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const refresh = () => {
      if (disposed || !isMainWindowContentVisible() || timer != null) return;
      timer = setTimeout(() => {
        timer = undefined;
        if (disposed || !isMainWindowContentVisible()) return;
        if (inFlight.current) {
          if (!queued) {
            queued = true;
            void inFlight.current.then(() => { queued = false; refresh(); });
          }
          return;
        }
        const read = async () => {
          const results = new Map<string, Map<string, LocalWindowUsage>>();
          for (let i = 0; i < queries.length; i += 4096) {
            const rows = await invoke<LocalWindowUsage[]>('antigravity_query_account_window_costs', {
              windows: queries.slice(i, i + 4096),
            });
            if (disposed) return;
            for (const row of rows) {
              const current = results.get(row.accountId) ?? new Map<string, LocalWindowUsage>();
              current.set(row.windowKey, row);
              results.set(row.accountId, current);
            }
          }
          setSnapshot({ signature, results });
        };
        inFlight.current = read().catch(error => console.warn('[Antigravity] local window usage', error))
          .finally(() => { inFlight.current = null; });
      }, 180);
    };
    const stopEvent = subscribeTauriEvent('antigravity:account-usage-ready', refresh);
    const stopVisibility = subscribeMainWindowContentVisibility(refresh);
    const poll = setInterval(refresh, 60_000);
    refresh();
    return () => {
      disposed = true;
      stopEvent();
      stopVisibility();
      clearInterval(poll);
      clearTimeout(timer);
    };
  }, [signature]);
  return snapshot?.signature === signature ? snapshot.results : undefined;
}
