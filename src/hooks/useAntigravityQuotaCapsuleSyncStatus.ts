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
    const unlisteners: UnlistenFn[] = [];

    const refresh = async () => {
      try {
        const status = await accountService.getAntigravityQuotaCapsuleSyncStatus(runtimeTarget);
        if (!cancelled) {
          setActive(Boolean(status?.enabled && status?.active));
        }
      } catch {
        if (!cancelled) {
          setActive(false);
        }
      }
    };

    void refresh();

    void listen(QUOTA_CAPSULE_SYNC_CHANGED_EVENT, () => {
      void refresh();
    })
      .then((unlisten) => {
        if (cancelled) {
          unlisten();
        } else {
          unlisteners.push(unlisten);
        }
      })
      .catch(() => {});

    void listen<{ platformId?: string }>('accounts:changed', (event) => {
      const platformId = event.payload?.platformId;
      if (!platformId || platformId === 'antigravity') {
        void refresh();
      }
    })
      .then((unlisten) => {
        if (cancelled) {
          unlisten();
        } else {
          unlisteners.push(unlisten);
        }
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [activeScope, capsuleEnabled, runtimeTarget]);

  return activeScope && capsuleEnabled && active;
}
