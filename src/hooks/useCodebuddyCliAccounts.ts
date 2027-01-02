import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { cliMemberId, useCodebuddyCliLoginStore, type CodebuddyCliLogin } from '../stores/useCodebuddyCliLoginStore';
import { cliLoginView } from '../presentation/codebuddyCli';
import { useWorkbuddyCliCredits } from './useWorkbuddyCliCredits';

export function useCodebuddyCliAccounts() {
  const saved = useCodebuddyCliLoginStore(state => state.accounts);
  const { lookup, refresh } = useWorkbuddyCliCredits(undefined, saved.length > 0);
  const accounts = useMemo(() => saved.map(account =>
    cliLoginView(account, lookup(cliMemberId(account.id), account.credits) ?? account.credits),
  ), [saved, lookup]);

  const refreshCredits = useCallback((account: CodebuddyCliLogin) =>
    refresh(cliMemberId(account.id), account.credits), [refresh]);
  return { accounts, refreshCredits };
}

function missingCredits({ needsLogin, credits }: CodebuddyCliLogin) {
  return !needsLogin && credits.remaining == null && !credits.updatedAt
    && !credits.refreshing && !credits.queued && !credits.error;
}

// The library and Codex only observe. The CLI page requests missing balances
// once when opened, after showing the local list, without changing pool membership.
export function useCodebuddyCliOverview() {
  const { accounts, refreshCredits } = useCodebuddyCliAccounts();
  const [batch, setBatch] = useState(false);
  const running = useRef(false);
  const refreshMany = useCallback(async (rows: CodebuddyCliLogin[], signal?: AbortSignal) => {
    if (running.current || !rows.length || signal?.aborted) return;
    running.current = true;
    setBatch(true);
    // Match the two native billing slots without filling the timeout queue.
    const queue = rows.slice();
    const worker = async () => {
      while (!signal?.aborted) {
        const row = queue.shift();
        if (!row) return;
        await refreshCredits(row);
      }
    };
    try {
      await Promise.all([worker(), worker()]);
    } finally {
      running.current = false;
      setBatch(false);
    }
  }, [refreshCredits]);

  useEffect(() => {
    const controller = new AbortController();
    const load = async () => {
      await useCodebuddyCliLoginStore.getState().load();
      const current = useCodebuddyCliLoginStore.getState();
      if (controller.signal.aborted || current.readError || !current.accounts.some(missingCredits)) return;
      const config = await invoke<{ codebuddy_cli_auto_refresh_minutes: number }>('get_general_config');
      if (config.codebuddy_cli_auto_refresh_minutes > 0) {
        await refreshMany(current.accounts.filter(missingCredits), controller.signal);
      }
    };
    void load().catch(() => console.warn('[CodeBuddy CLI] Initial credit refresh unavailable'));
    return () => controller.abort();
  }, [refreshMany]);

  return { accounts, refreshCredits, refreshMany, batch };
}
