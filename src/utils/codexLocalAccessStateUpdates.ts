import { isMainWindowContentVisible, subscribeMainWindowContentVisibility } from './mainWindowContentVisibility';
import { subscribeTauriEvent } from './tauriEventListener';

const POLL_INTERVAL_MS = 60_000;

/** Coalesce service notifications and optional snapshot polls while hidden or already reading. */
export function subscribeCodexLocalAccessStateUpdates(
  refresh: () => Promise<unknown>,
  poll?: () => Promise<unknown>,
) {
  const event = 'codex-local-access-state-updated';
  let running = false;
  let refreshQueued = false;
  let pollQueued = false;
  let disposed = false;
  let timer: number | undefined;

  async function drain() {
    if (running || disposed) return;
    running = true;
    try {
      while ((refreshQueued || pollQueued) && !disposed && isMainWindowContentVisible()) {
        // A service update already includes the snapshot read.
        const read = refreshQueued ? refresh : poll;
        refreshQueued = false;
        pollQueued = false;
        try {
          await read?.();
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
    refreshQueued = true;
    void drain();
  };

  const stopPolling = () => {
    if (timer === undefined) return;
    window.clearInterval(timer);
    timer = undefined;
  };
  const onVisibilityChanged = () => {
    if (!isMainWindowContentVisible()) {
      stopPolling();
      pollQueued = poll !== undefined;
      return;
    }
    if (poll && timer === undefined) {
      timer = window.setInterval(() => {
        if (running || !isMainWindowContentVisible()) return;
        pollQueued = true;
        void drain();
      }, POLL_INTERVAL_MS);
    }
    void drain();
  };
  window.addEventListener(event, onUpdated);
  const unsubscribeVisibility = subscribeMainWindowContentVisibility(onVisibilityChanged);
  const unsubscribe = subscribeTauriEvent(event, onUpdated);
  onVisibilityChanged();
  return () => {
    disposed = true;
    stopPolling();
    unsubscribeVisibility();
    window.removeEventListener(event, onUpdated);
    unsubscribe();
  };
}
