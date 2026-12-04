import { useEffect, useState } from 'react';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import * as accountService from '../services/accountService';
import type { AntigravityRuntimeTarget } from '../utils/antigravityRuntimeTarget';

const QUOTA_CAPSULE_SYNC_CHANGED_EVENT = 'antigravity:quota-capsule-sync-changed';

export function useAntigravityQuotaCapsuleSyncStatus(
  capsuleEnabled: boolean,
  runtimeTarget?: AntigravityRuntimeTarget,
  activeScope = true,
): boolean {
  const [active, setActive] = useState(false);

  useEffect(() => {
    if (!activeScope || !capsuleEnabled) {
      setActive(false);
      return;
    }

    let cancelled = false;
    let requestId = 0;
    const unlisteners: UnlistenFn[] = [];

    const refresh = async () => {
      const id = ++requestId;
      const status = await accountService.getAntigravityQuotaCapsuleSyncStatus(runtimeTarget)
        .catch(() => null);
      if (!cancelled && id === requestId) {
        setActive(Boolean(status?.enabled && status?.active));
      }
    };

    const register = async (subscription: Promise<UnlistenFn>) => {
      const unlisten = await subscription.catch(() => null);
      if (unlisten) {
        if (cancelled) unlisten();
        else unlisteners.push(unlisten);
      }
    };

    setActive(false);
    void Promise.all([
      register(listen(QUOTA_CAPSULE_SYNC_CHANGED_EVENT, () => { void refresh(); })),
      register(listen<{ platformId?: string }>('accounts:changed', ({ payload }) => {
        if (!payload?.platformId || payload.platformId === 'antigravity') {
          void refresh();
        }
      })),
    ]).then(() => {
      if (!cancelled) void refresh();
    });

    return () => {
      cancelled = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [activeScope, capsuleEnabled, runtimeTarget]);

  return activeScope && capsuleEnabled && active;
}
