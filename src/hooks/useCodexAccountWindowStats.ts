import { useEffect, useRef, useState } from 'react';
import type { CodexAccount } from '../types/codex';
import type { CodexQuotaUpdate } from '../utils/codexQuotaSync';
import { CURRENT_ACCOUNT_CHANGED_EVENT, type AccountSyncEventPayload } from '../utils/accountSyncEvents';
import { subscribeTauriEvent } from '../utils/tauriEventListener';
import { isMainWindowContentVisible, subscribeMainWindowContentVisibility } from '../utils/mainWindowContentVisibility';
import { queryCodexLocalAccessAccountWindowStats } from '../services/codexLocalAccessService';
import { buildCodexAccountWindowStatsScope, createCodexAccountWindowStatsReader, EMPTY_CODEX_ACCOUNT_WINDOW_STATS, retainCodexAccountWindowStats } from '../utils/codexAccountWindowStats';

/** Window statistics follow semantic quota windows; background request activity refreshes them in bounded batches. */
export function useCodexAccountWindowStats(active: boolean, accounts: readonly CodexAccount[], memberIds: readonly string[],
  usage?: Parameters<typeof buildCodexAccountWindowStatsScope>[3]) {
  const inputs = useRef({ active, accounts, memberIds, usage });
  inputs.current = { active, accounts, memberIds, usage };
  const [snapshot, setSnapshot] = useState(EMPTY_CODEX_ACCOUNT_WINDOW_STATS);
  const readerRef = useRef<ReturnType<typeof createCodexAccountWindowStatsReader> | null>(null);
  const scope = active ? buildCodexAccountWindowStatsScope(accounts, memberIds, Math.floor(Date.now() / 1000), usage) : null;

  useEffect(() => {
    const reader = createCodexAccountWindowStatsReader({
      read: queryCodexLocalAccessAccountWindowStats,
      canRead: () => inputs.current.active && isMainWindowContentVisible(),
      onChange: setSnapshot,
      onError: (error) => console.warn('[Codex Window Stats] background refresh failed:', error),
    });
    readerRef.current = reader;
    return () => { reader.dispose(); readerRef.current = null; };
  }, []);

  useEffect(() => {
    const reader = readerRef.current;
    if (!active || !reader) return;
    let disposed = false;
    let timer: number | undefined;
    const refresh = () => {
      if (disposed || !isMainWindowContentVisible()) return;
      const latest = inputs.current;
      reader.setScope(buildCodexAccountWindowStatsScope(latest.accounts, latest.memberIds, Math.floor(Date.now() / 1000), latest.usage));
      reader.refresh();
    };
    const stopTimer = () => {
      if (timer === undefined) return;
      window.clearInterval(timer);
      timer = undefined;
    };
    const syncVisibility = () => {
      if (!isMainWindowContentVisible()) {
        stopTimer();
      } else if (timer === undefined) {
        // Periodic reads also pick up log maintenance and quota window resets.
        timer = window.setInterval(refresh, 30_000);
        refresh();
      }
    };
    const stopVisibility = subscribeMainWindowContentVisibility(syncVisibility);
    syncVisibility();
    const stopQuota = subscribeTauriEvent<CodexQuotaUpdate>('codex:quota-updated', ({ payload }) => {
      if (inputs.current.memberIds.includes(payload.account_id)) refresh();
    });
    const stopSwitch = subscribeTauriEvent<AccountSyncEventPayload>(CURRENT_ACCOUNT_CHANGED_EVENT, ({ payload }) => {
      if (payload?.platformId === 'codex') refresh();
    });
    const stopService = subscribeTauriEvent('codex-local-access-state-updated', refresh);
    const stopUsage = subscribeTauriEvent('codex-local-access-usage-committed', refresh);
    window.addEventListener('codex-local-access-state-updated', refresh);
    window.addEventListener('focus', refresh);
    return () => {
      disposed = true;
      // Keep the physical worker occupied until its native read actually ends,
      // even if the user leaves and re-enters the overview meanwhile.
      reader.setScope(null);
      stopTimer();
      stopVisibility();
      stopQuota(); stopSwitch(); stopService(); stopUsage();
      window.removeEventListener('codex-local-access-state-updated', refresh);
      window.removeEventListener('focus', refresh);
    };
  }, [active]);

  useEffect(() => { readerRef.current?.setScope(scope); }, [active, scope?.key]);
  // Filter at render time too: unaffected windows stay visible, expired/removed ones never leak a frame.
  return active ? retainCodexAccountWindowStats(snapshot, scope) : EMPTY_CODEX_ACCOUNT_WINDOW_STATS;
}
