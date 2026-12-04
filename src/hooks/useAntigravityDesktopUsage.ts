import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { useEffect, useState } from 'react';
import { listActiveAccounts, type DesktopAccountUsage } from '../services/antigravityLegacyInstanceService';

export function useAntigravityDesktopUsage(enabled: boolean) {
  const [usage, setUsage] = useState<DesktopAccountUsage[]>();
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!enabled) return;
    let disposed = false;
    let pending = false;
    let again = false;
    let unsubscribe: UnlistenFn | undefined;

    async function reload() {
      if (disposed || document.visibilityState !== 'visible') return;
      if (pending) {
        again = true;
        return;
      }
      pending = true;
      try {
        const active = await listActiveAccounts();
        if (!disposed) {
          setUsage(active);
          setFailed(false);
        }
      } catch {
        if (!disposed) {
          setUsage(undefined);
          setFailed(true);
        }
      } finally {
        pending = false;
        if (again) {
          again = false;
          void reload();
        }
      }
    }

    void reload();
    const timer = window.setInterval(reload, 15_000);
    document.addEventListener('visibilitychange', reload);
    void listen('antigravity:desktop-usage-changed', reload).then((unlisten) => {
      if (disposed) unlisten();
      else unsubscribe = unlisten;
    }).catch(() => { /* periodic refresh remains available */ });
    return () => {
      disposed = true;
      window.clearInterval(timer);
      document.removeEventListener('visibilitychange', reload);
      unsubscribe?.();
    };
  }, [enabled]);

  return { usage, failed };
}
