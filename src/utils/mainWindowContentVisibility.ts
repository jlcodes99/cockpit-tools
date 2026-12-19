import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { listenSafely } from './tauriEventListener';
import { isWindowsRuntime } from './windowsOperationError';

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
  const nativeWindow = isTauri() && isWindowsRuntime() ? getCurrentWindow() : undefined;
  const useNativeVisibility = nativeWindow?.label === 'main';
  // Wait for the HWND state before starting UI-only work in a hidden window.
  nativeVisible = !useNativeVisibility;
  let visible = isMainWindowContentVisible();

  function notifyIfChanged() {
    const next = isMainWindowContentVisible();
    if (next === visible) return;
    visible = next;
    for (const listener of listeners) listener();
  }

  document.addEventListener('visibilitychange', notifyIfChanged);
  if (useNativeVisibility) {
    let receivedNativeEvent = false;
    void listenSafely<boolean>(VISIBILITY_EVENT, ({ payload }) => {
      if (disposed) return;
      receivedNativeEvent = true;
      nativeVisible = payload;
      notifyIfChanged();
    }, { target: { kind: 'WebviewWindow', label: 'main' } }).then(async (cleanup) => {
      if (disposed) {
        cleanup();
        return;
      }
      unlisten = cleanup;
      const [shown, minimized] = await Promise.all([nativeWindow.isVisible(), nativeWindow.isMinimized()]);
      if (disposed || receivedNativeEvent) return;
      nativeVisible = shown && !minimized;
      notifyIfChanged();
    }).catch(() => {
      if (disposed || receivedNativeEvent) return;
      nativeVisible = true;
      notifyIfChanged();
    });
  }

  return () => {
    disposed = true;
    document.removeEventListener('visibilitychange', notifyIfChanged);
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
