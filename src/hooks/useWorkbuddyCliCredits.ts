import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listenSafely } from '../utils/tauriEventListener';
import type { CodexLocalAccessState, WorkbuddyCliCreditRow, WorkbuddyCliCredits } from '../types/codexLocalAccess';

type Members = NonNullable<CodexLocalAccessState['workbuddyCli']>['members'];

function identityUnknown(value?: WorkbuddyCliCredits | null) {
  return value?.error === 'identity_mismatch' || value?.error === 'identity_unverified';
}

function mergeCredits(
  current: WorkbuddyCliCredits | undefined,
  next: WorkbuddyCliCredits,
): WorkbuddyCliCredits {
  // The backend clears observations that no longer belong to this login.
  // A previous snapshot or a stale service header must not resurrect them.
  if (identityUnknown(next)) return { ...next, remaining: null, expiring24h: null, nextExpiryAt: null, updatedAt: null };
  if (!current || (current.updatedAt ?? 0) <= (next.updatedAt ?? 0)) return next;
  return current.refreshing && !next.refreshing ? { ...current, refreshing: false } : current;
}

/** One subscriber per page, not per card. The backend owns polling and sign-in. */
export function useWorkbuddyCliCredits(members?: Members) {
  const [rows, setRows] = useState<Map<string, WorkbuddyCliCredits>>(() => new Map());
  const active = useRef(new Set<string>());
  const revisions = useRef(new Map<string, number>());
  const lastService = useRef(new Map<string, string>());

  const accept = useCallback(({ memberId, credits }: WorkbuddyCliCreditRow) => {
    if (!memberId.startsWith('workbuddy-oauth:') || !credits) return;
    setRows(previous => {
      const current = previous.get(memberId);
      const merged = mergeCredits(current, credits);
      if (merged === current) return previous;
      return new Map(previous).set(memberId, merged);
    });
  }, []);

  const observe = useCallback((row: WorkbuddyCliCreditRow) => {
    if (!row.credits.refreshing) {
      revisions.current.set(row.memberId, (revisions.current.get(row.memberId) ?? 0) + 1);
    }
    accept(row);
  }, [accept]);

  // A failed refresh or expiry can change a snapshot without changing the
  // last-success timestamp. Ignore unchanged polls, not these transitions.
  useEffect(() => {
    if (!members) return;
    const previous = lastService.current;
    const next = new Map<string, string>();
    for (const { memberId, credits } of members) {
      if (!credits) continue;
      const signature = JSON.stringify(credits);
      next.set(memberId, signature);
      if (previous.get(memberId) === signature) continue;
      if (previous.has(memberId)) observe({ memberId, credits });
      else accept({ memberId, credits });
    }
    lastService.current = next;
  }, [members, accept, observe]);

  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    const changed = new Set<string>();
    const attach = async () => {
      // Subscribe before reading the snapshot so a completion during the read
      // cannot be replaced by cached data with the same last-success time.
      const off = await listenSafely<WorkbuddyCliCreditRow>('workbuddy-cli-credits-updated', ({ payload }) => {
        if (disposed || !payload?.memberId || !payload.credits) return;
        changed.add(payload.memberId);
        observe(payload);
      }).catch(() => undefined);
      if (disposed) { off?.(); return; }
      stop = off;
      const snapshot = await invoke<WorkbuddyCliCreditRow[]>('get_workbuddy_cli_credit_status').catch(() => []);
      if (disposed) return;
      for (const row of snapshot) {
        if (!changed.has(row.memberId) && !revisions.current.has(row.memberId)) accept(row);
      }
    };
    void attach();
    return () => { disposed = true; stop?.(); };
  }, [accept, observe]);

  const refresh = useCallback(async (memberId: string, shown: WorkbuddyCliCredits) => {
    if (shown.refreshing || active.current.has(memberId) || !memberId.startsWith('workbuddy-oauth:')) return;
    const version = (revisions.current.get(memberId) ?? 0) + 1;
    revisions.current.set(memberId, version);
    active.current.add(memberId);
    accept({ memberId, credits: { ...shown, refreshing: true } });
    try {
      const result = await invoke<WorkbuddyCliCreditRow>('refresh_workbuddy_cli_credits', { memberId });
      if (result.memberId !== memberId || !result.credits) throw new Error('invalid credit response');
      if (revisions.current.get(memberId) === version) accept(result);
    } catch {
      // Never surface an untrusted backend error, path or login identifier.
      if (revisions.current.get(memberId) === version) {
        accept({ memberId, credits: { ...shown, stale: true, error: 'quota_unavailable', refreshing: false } });
      }
    } finally {
      active.current.delete(memberId);
    }
  }, [accept]);

  const lookup = useCallback((memberId: string, seed?: WorkbuddyCliCredits | null) => {
    return rows.get(memberId) ?? (seed ? mergeCredits(undefined, seed) : undefined);
  }, [rows]);
  return { lookup, refresh };
}
