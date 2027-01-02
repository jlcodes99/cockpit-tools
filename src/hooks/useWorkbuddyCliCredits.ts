import { useCallback, useEffect, useRef, useSyncExternalStore } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listenSafely } from '../utils/tauriEventListener';
import type { WorkbuddyCliCreditRow, WorkbuddyCliCredits, WorkbuddyCliMember } from '../types/codexLocalAccess';

type Credits = WorkbuddyCliCredits;
type Row = WorkbuddyCliCreditRow;
type Origin = 'service' | 'initial' | 'event' | 'reply' | 'local';

function safeCredits(next: Credits): Credits {
  if (next.error !== 'identity_mismatch' && next.error !== 'identity_unverified') return next;
  return { ...next, planType: null, groups: [], remaining: null, expiring24h: null, nextExpiryAt: null, updatedAt: null };
}

// The API view, account overview and individual cards share one sequence of
// observations. No login data or balances are persisted by the webview.
let rows = new Map<string, Credits>();
const listeners = new Set<() => void>();
const pending = new Map<string, symbol>();
let disconnect: (() => void) | undefined;

function accept({ memberId, credits }: Row, origin: Origin) {
  if (!memberId?.startsWith('workbuddy-oauth:') || !credits) return;
  const previous = rows.get(memberId);
  const next = safeCredits(credits);
  if (previous && origin !== 'local') {
    if (previous.revision != null) {
      // A delayed queued event must not replace a completed refresh, even
      // when both contain exactly the same last-success timestamp.
      if (next.revision == null || next.revision < previous.revision) return;
      if (next.revision === previous.revision && origin !== 'reply') return;
    } else if (next.revision == null) {
      // Older builds have no sequence number. Preserve a newer observation
      // but still accept identity revocation and same-time expiry changes.
      if (origin === 'initial') return;
      if (next.error !== 'identity_mismatch' && next.error !== 'identity_unverified'
          && (previous.updatedAt ?? 0) > (next.updatedAt ?? 0)) return;
    }
  }
  if (!next.refreshing && !next.queued) pending.delete(memberId);
  rows = new Map(rows).set(memberId, next);
  listeners.forEach(notify => notify());
}

function connect() {
  let disposed = false;
  let stop: (() => void) | undefined;
  const attach = async () => {
    const off = await listenSafely<Row>('workbuddy-cli-credits-updated', ({ payload }) => {
      if (!disposed && payload) accept(payload, 'event');
    }).catch(() => undefined);
    if (disposed) { off?.(); return; }
    stop = off;
    const snapshot = await invoke<Row[]>('get_workbuddy_cli_credit_status').catch(() => []);
    if (!disposed) snapshot.forEach(row => accept(row, 'initial'));
  };
  void attach();
  return () => { disposed = true; stop?.(); };
}

function subscribe(notify: () => void) {
  listeners.add(notify);
  if (listeners.size === 1) disconnect = connect();
  return () => {
    listeners.delete(notify);
    if (!listeners.size) {
      disconnect?.();
      disconnect = undefined;
      pending.clear();
      rows = new Map();
    }
  };
}
const inactive = () => () => {};
const snapshot = () => rows;

async function refresh(memberId: string, shown: Credits) {
  const current = rows.get(memberId) ?? shown;
  if (current.refreshing || current.queued || pending.has(memberId) || !memberId.startsWith('workbuddy-oauth:')) return;
  const ticket = Symbol();
  const session = disconnect;
  pending.set(memberId, ticket);
  accept({ memberId, credits: { ...current, refreshing: true, queued: false } }, 'local');
  try {
    const result = await invoke<Row>('refresh_workbuddy_cli_credits', { memberId });
    if (result.memberId !== memberId || !result.credits) throw new Error('invalid credit response');
    const latest = rows.get(memberId);
    // A poll or event may have settled the optimistic state while this invoke
    // was still in flight. A newer native revision still wins, but an older
    // request must never settle a second click or a remounted page.
    if (pending.get(memberId) === ticket || (session === disconnect && !pending.has(memberId)
        && result.credits.revision != null && result.credits.revision > (latest?.revision ?? 0))) {
      accept(result, 'reply');
    }
  } catch {
    if (pending.get(memberId) === ticket) {
      const observed = rows.get(memberId) ?? current;
      accept({ memberId, credits: { ...observed, stale: true, error: 'quota_unavailable',
        refreshing: false, queued: false } }, 'local');
    }
  } finally {
    if (pending.get(memberId) === ticket) pending.delete(memberId);
  }
  return rows.get(memberId);
}

export function useWorkbuddyCliCredits(members?: readonly WorkbuddyCliMember[], enabled = true) {
  const observed = useSyncExternalStore(enabled ? subscribe : inactive, snapshot, snapshot);
  const lastService = useRef(new Map<string, string>());
  useEffect(() => {
    if (!enabled || !members) return;
    const previous = lastService.current;
    const seen = new Map<string, string>();
    for (const { memberId, credits } of members) {
      if (!credits) continue;
      const signature = String(credits.revision ?? JSON.stringify(credits));
      seen.set(memberId, signature);
      if (previous.get(memberId) !== signature || !rows.has(memberId)) {
        accept({ memberId, credits }, 'service');
      }
    }
    lastService.current = seen;
  }, [members, enabled]);

  const lookup = useCallback((memberId: string, seed?: Credits | null) => {
    const update = observed.get(memberId);
    // Reopening an account list may capture a newer credential state than the
    // last event, especially when a reauthorization finished off this page.
    if (seed && (!update || (seed.revision ?? 0) > (update.revision ?? 0))) return safeCredits(seed);
    return update;
  }, [observed]);
  return { lookup, refresh };
}
