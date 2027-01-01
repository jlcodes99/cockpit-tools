import { useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react';
import { GripVertical, Maximize, Maximize2, Minimize, PictureInPicture2, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  dragLogWindow, logWindowRect, RESIZE_EDGES,
  type FloatingMode, type LogViewerMode, type LogWindowHandle, type LogWindowRect, type LogWindowSize,
} from './logViewerGeometry';

interface LogViewerWindowProps {
  mode: Exclude<LogViewerMode, 'closed'>;
  onModeChange: (mode: LogViewerMode) => void;
  onFind: () => void;
  detail: ReactNode;
  follow: ReactNode;
  children: ReactNode;
}

interface Drag {
  id: number;
  handle: LogWindowHandle;
  start: LogWindowRect;
  x: number;
  y: number;
}

export function LogViewerWindow({ mode, onModeChange, onFind, detail, follow, children }: LogViewerWindowProps) {
  const { t } = useTranslation();
  const bounds = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const drag = useRef<Drag | null>(null);
  const [space, setSpace] = useState<LogWindowSize>({ width: 0, height: 0 });
  const [frames, setFrames] = useState<Partial<Record<FloatingMode, LogWindowRect>>>({});
  const compact = mode === 'minimized';
  const maximized = mode === 'maximized';
  const rect = logWindowRect(mode, space, maximized ? undefined : frames[mode]);
  const title = t('nav.logs');
  const moveHint = t('logViewer.moveHint');
  const compactLabel = compact ? t('common.windowRestore') : t('logViewer.compact');
  const sizeLabel = maximized ? t('common.windowRestore') : t('common.windowMaximize');

  useLayoutEffect(() => {
    const area = bounds.current!;
    const measure = () => {
      const { clientWidth: width, clientHeight: height } = area;
      setSpace(previous => previous.width === width && previous.height === height ? previous : { width, height });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(area);
    if (document.activeElement instanceof HTMLElement && !panel.current?.contains(document.activeElement)) {
      opener.current = document.activeElement;
    }
    panel.current?.focus({ preventScroll: true });
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(() => { drag.current = null; }, [mode, space]);

  function close() {
    onModeChange('closed');
    if (opener.current?.isConnected) opener.current.focus({ preventScroll: true });
  }

  function toggleSize() {
    onModeChange(mode === 'expanded' ? 'maximized' : 'expanded');
  }

  function startDrag(event: PointerEvent<HTMLElement>, handle: LogWindowHandle) {
    if (maximized || !event.isPrimary || event.button !== 0 || drag.current) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { id: event.pointerId, start: rect, handle, x: event.clientX, y: event.clientY };
  }

  function updateDrag(event: PointerEvent<HTMLElement>) {
    const action = drag.current;
    if (maximized || !action || action.id !== event.pointerId) return;
    const next = dragLogWindow(mode, space, action.start, action.handle,
      event.clientX - action.x, event.clientY - action.y);
    setFrames(previous => ({ ...previous, [mode]: next }));
  }

  function endDrag(event: PointerEvent<HTMLElement>) {
    if (event.pointerId === drag.current?.id) drag.current = null;
  }

  function handleMoveKey(event: KeyboardEvent<HTMLElement>) {
    if (maximized || event.altKey || event.metaKey || event.ctrlKey) return;
    const dx = event.key === 'ArrowRight' ? 16 : event.key === 'ArrowLeft' ? -16 : 0;
    const dy = event.key === 'ArrowDown' ? 16 : event.key === 'ArrowUp' ? -16 : 0;
    if (!dx && !dy) return;
    event.preventDefault();
    const next = event.shiftKey
      ? { ...rect, width: rect.width + dx, height: rect.height + dy }
      : { ...rect, left: rect.left + dx, top: rect.top + dy };
    setFrames(previous => ({ ...previous, [mode]: logWindowRect(mode, space, next) }));
  }

  function handleKey(event: KeyboardEvent<HTMLElement>) {
    if (event.defaultPrevented || event.nativeEvent.isComposing || event.keyCode === 229) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      onFind();
    }
  }

  return (
    <div className="log-viewer-bounds" ref={bounds}>
      <section
        ref={panel}
        role="dialog"
        aria-labelledby="log-viewer-title"
        className="log-viewer-window"
        data-mode={mode}
        style={rect}
        tabIndex={-1}
        onKeyDown={handleKey}
        onPointerMove={updateDrag}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onLostPointerCapture={endDrag}
      >
        <header className="log-viewer-header">
          <div
            className="log-viewer-handle"
            title={maximized ? sizeLabel : moveHint}
            role={maximized ? undefined : 'group'}
            aria-label={maximized ? undefined : moveHint}
            tabIndex={maximized ? undefined : 0}
            onKeyDown={handleMoveKey}
            onPointerDown={event => startDrag(event, 'move')}
            onDoubleClick={toggleSize}
          >
            {!maximized && <GripVertical size={16} aria-hidden="true" />}
            <h2 id="log-viewer-title" title={title}>{title}</h2>
            {detail}
          </div>
          {follow}
          <div className="log-viewer-window-actions">
            <button type="button" className="workspace-icon-btn" title={compactLabel} aria-label={compactLabel}
              onClick={() => onModeChange(compact ? 'expanded' : 'minimized')}>
              {compact ? <Maximize2 size={15} aria-hidden="true" /> : <PictureInPicture2 size={16} aria-hidden="true" />}
            </button>
            {!compact && (
              <button type="button" className="workspace-icon-btn" title={sizeLabel} aria-label={sizeLabel}
                onClick={toggleSize}>
                {maximized ? <Minimize size={16} aria-hidden="true" /> : <Maximize size={15} aria-hidden="true" />}
              </button>
            )}
            <button type="button" className="workspace-icon-btn" title={t('common.close')}
              aria-label={t('common.close')} onClick={close}>
              <X size={17} aria-hidden="true" />
            </button>
          </div>
        </header>
        {children}
        {!maximized && RESIZE_EDGES.map(edge => (
          <span key={edge} aria-hidden="true" className="log-viewer-resize" data-edge={edge}
            onPointerDown={event => startDrag(event, edge)}>
            {edge === 'se' && (
              <svg width="16" height="16" viewBox="0 0 16 16" fill="none">
                <path d="M3 13 13 3M8 13l5-5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
              </svg>
            )}
          </span>
        ))}
      </section>
    </div>
  );
}
