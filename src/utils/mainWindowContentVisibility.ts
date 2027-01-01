import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { listenSafely } from './tauriEventListener';
import { isMacOSRuntime, isWindowsRuntime } from './windowsOperationError';

const VISIBILITY_EVENT = 'main-window-content-visibility';
const listeners = new Set<() => void>();
let nativeVisible = true;
let stopWatching: (() => void) | undefined;

export function isMainWindowContentVisible(): boolean {
  return !document.hidden && nativeVisible;
}

function watchVisibility() {
  let disposed = false;
  let unlisten: (() => void) | undefined;
  const nativeWindow =
    isTauri() && (isWindowsRuntime() || isMacOSRuntime()) ? getCurrentWindow() : undefined;
  const useNativeVisibility = nativeWindow?.label === 'main';
  // Wait for the native window state before starting UI-only work in a hidden window.
  nativeVisible = !useNativeVisibility;
  let visible = isMainWindowContentVisible();
  const RETRY_DELAYS_MS = [500, 1_500, 4_500];
  let receivedNativeEvent = false;
  let connectingNative = false;
  let needsNativeRetry = false;
  let retryAttempts = 0;
  let retryTimer: ReturnType<typeof globalThis.setTimeout> | undefined;

  function clearRetryTimer() {
    if (retryTimer !== undefined) {
      globalThis.clearTimeout(retryTimer);
      retryTimer = undefined;
    }
  }

  function notifyIfChanged() {
    const next = isMainWindowContentVisible();
    if (next === visible) return;
    visible = next;
    for (const listener of listeners) listener();
  }

  async function refreshNativeSnapshot() {
    if (!nativeWindow || disposed || receivedNativeEvent) return;
    const [shown, minimized] = await Promise.all([nativeWindow.isVisible(), nativeWindow.isMinimized()]);
    if (disposed || receivedNativeEvent) return;
    nativeVisible = shown && !minimized;
    notifyIfChanged();
  }

  function scheduleNativeRetry() {
    if (disposed || receivedNativeEvent || retryTimer !== undefined || retryAttempts >= RETRY_DELAYS_MS.length) {
      return;
    }
    const delay = RETRY_DELAYS_MS[retryAttempts++];
    retryTimer = globalThis.setTimeout(() => {
      retryTimer = undefined;
      if (!disposed && !receivedNativeEvent && needsNativeRetry) {
        connectNativeVisibility();
      }
    }, delay);
  }

  function connectNativeVisibility() {
    if (!useNativeVisibility || !nativeWindow || disposed || connectingNative) {
      return;
    }
    clearRetryTimer();
    connectingNative = true;
    needsNativeRetry = false;
    const attach = unlisten
      ? Promise.resolve()
      : listenSafely<boolean>(VISIBILITY_EVENT, ({ payload }) => {
          if (disposed) return;
          receivedNativeEvent = true;
          needsNativeRetry = false;
          clearRetryTimer();
          nativeVisible = payload;
          notifyIfChanged();
        }, { target: { kind: 'WebviewWindow', label: 'main' } }).then((cleanup) => {
          if (disposed) {
            cleanup();
            return;
          }
          unlisten = cleanup;
        });
    void attach
      .then(() => refreshNativeSnapshot())
      .then(() => {
        connectingNative = false;
        retryAttempts = 0;
      })
      .catch(() => {
        connectingNative = false;
        if (disposed) return;
        needsNativeRetry = true;
        if (!receivedNativeEvent) {
          nativeVisible = true;
          notifyIfChanged();
          scheduleNativeRetry();
        }
      });
  }

  function handleDocumentVisibilityChange() {
    if (needsNativeRetry) {
      connectNativeVisibility();
    }
    notifyIfChanged();
  }

  document.addEventListener('visibilitychange', handleDocumentVisibilityChange);
  connectNativeVisibility();

  return () => {
    disposed = true;
    clearRetryTimer();
    document.removeEventListener('visibilitychange', handleDocumentVisibilityChange);
    unlisten?.();
    nativeVisible = true;
  };
}

export function subscribeMainWindowContentVisibility(listener: () => void): () => void {
  const subscriber = () => listener();
  listeners.add(subscriber);
  stopWatching ??= watchVisibility();
  return () => {
    listeners.delete(subscriber);
    if (!listeners.size) {
      stopWatching?.();
      stopWatching = undefined;
    }
  };
}

/** Resume at the normal cadence, leaving immediate catch-up to state notifications. */
export function subscribeVisibleInterval(
  callback: (canContinue: () => boolean) => void,
  intervalMs: number,
): () => void {
  let stopTimer: (() => void) | undefined;
  const sync = () => {
    if (!isMainWindowContentVisible()) {
      stopTimer?.();
      stopTimer = undefined;
    } else if (!stopTimer) {
      // A batch started before a hide/restore must not resume with stale inputs.
      let active = true;
      const canContinue = () => active && isMainWindowContentVisible();
      const id = window.setInterval(() => {
        if (canContinue()) callback(canContinue);
      }, intervalMs);
      stopTimer = () => {
        active = false;
        window.clearInterval(id);
      };
    }
  };
  const unsubscribe = subscribeMainWindowContentVisibility(sync);
  sync();
  return () => {
    stopTimer?.();
    stopTimer = undefined;
    unsubscribe();
  };
}
