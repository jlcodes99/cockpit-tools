import { useEffect, useMemo, useState } from 'react';
import { TauriEvent } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useTranslation } from 'react-i18next';
import { subscribeTauriEvent } from '../../utils/tauriEventListener';

const RESIZE_SYNC_DEBOUNCE_MS = 80;

function logWindowError(error: unknown) {
  console.warn('[Window] Windows title bar:', error);
}

function resolveCurrentWindowSafe() {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

export function WindowsWindowTitlebar() {
  const { t } = useTranslation();
  const currentWindow = useMemo(resolveCurrentWindowSafe, []);
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!currentWindow) return;
    let active = true;
    let resizeTimer: ReturnType<typeof setTimeout> | null = null;
    const refresh = () => {
      void currentWindow
        .isMaximized()
        .then((value) => {
          if (active) {
            setMaximized((prev) => (prev === value ? prev : value));
          }
        })
        .catch(logWindowError);
    };
    const scheduleRefresh = () => {
      if (resizeTimer !== null) {
        clearTimeout(resizeTimer);
      }
      resizeTimer = setTimeout(() => {
        resizeTimer = null;
        if (active) {
          refresh();
        }
      }, RESIZE_SYNC_DEBOUNCE_MS);
    };
    const unsubscribe = subscribeTauriEvent(TauriEvent.WINDOW_RESIZED, scheduleRefresh, {
      target: { kind: 'Window', label: currentWindow.label },
    });
    refresh();
    return () => {
      active = false;
      if (resizeTimer !== null) {
        clearTimeout(resizeTimer);
      }
      unsubscribe();
    };
  }, [currentWindow]);

  const minimizeLabel = t('common.windowMinimize');
  const maximizeLabel = t(maximized ? 'common.windowRestore' : 'common.windowMaximize');
  const closeLabel = t('common.close');

  return (
    <header className="windows-window-titlebar">
      <div className="windows-window-drag" data-tauri-drag-region />
      <div className="windows-window-controls">
        <button
          type="button"
          className="windows-window-control"
          title={minimizeLabel}
          aria-label={minimizeLabel}
          onClick={() => void currentWindow?.minimize().catch(logWindowError)}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <line
              x1="0"
              y1="5"
              x2="10"
              y2="5"
              stroke="currentColor"
              strokeWidth="1.15"
              shapeRendering="crispEdges"
            />
          </svg>
        </button>
        <button
          type="button"
          className="windows-window-control"
          title={maximizeLabel}
          aria-label={maximizeLabel}
          onClick={() => void currentWindow?.toggleMaximize().catch(logWindowError)}
        >
          {maximized ? (
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
              <path
                d="M2.5 2.5V0.75H9.25V7.5H7.5"
                stroke="currentColor"
                strokeWidth="1.1"
              />
              <rect
                x="0.75"
                y="2.5"
                width="6.75"
                height="6.75"
                rx="0.6"
                stroke="currentColor"
                strokeWidth="1.1"
              />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
              <rect
                x="0.75"
                y="0.75"
                width="8.5"
                height="8.5"
                rx="0.6"
                stroke="currentColor"
                strokeWidth="1.1"
              />
            </svg>
          )}
        </button>
        <button
          type="button"
          className="windows-window-control windows-window-control-close"
          title={closeLabel}
          aria-label={closeLabel}
          onClick={() => void currentWindow?.close().catch(logWindowError)}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <path
              d="M1 1L9 9M9 1L1 9"
              stroke="currentColor"
              strokeWidth="1.2"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </div>
    </header>
  );
}
