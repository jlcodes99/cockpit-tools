import { isMainWindowContentVisible, subscribeMainWindowContentVisibility } from './mainWindowContentVisibility';
import { subscribeTauriEvent } from './tauriEventListener';

/** Coalesce service notifications while a snapshot is in flight or the page is hidden. */
export function subscribeCodexLocalAccessStateUpdates(refresh: () => Promise<unknown>) {
  const event = 'codex-local-access-state-updated';
  let running = false;
  let queued = false;
  let disposed = false;

  async function drain() {
    if (running) return;
    running = true;
    try {
      while (queued && !disposed && isMainWindowContentVisible()) {
        queued = false;
        try {
          await refresh();
        } catch (error) {
          if (!disposed) console.error('Failed to refresh Codex API service state:', error);
        }
      }
    } finally {
      running = false;
    }
  }

  const onUpdated = () => {
    if (disposed) return;
    queued = true;
    void drain();
  };
  window.addEventListener(event, onUpdated);
  const unsubscribeVisibility = subscribeMainWindowContentVisibility(drain);
  const unsubscribe = subscribeTauriEvent(event, onUpdated);
  return () => {
    disposed = true;
    unsubscribeVisibility();
    window.removeEventListener(event, onUpdated);
    unsubscribe();
  };
}
