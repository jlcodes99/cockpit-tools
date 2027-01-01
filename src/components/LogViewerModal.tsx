import { SingleSelectDropdown } from './SingleSelectDropdown';
import { useLogContentFilter } from '../hooks/useLogContentFilter';
import { isMainWindowContentVisible, subscribeMainWindowContentVisibility } from '../utils/mainWindowContentVisibility';
import type { LogLevelFilter } from '../utils/logContentFilter';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDownToLine, Check, ClipboardCopy, Copy, Eraser, FileText, FolderOpen,
  ListFilter, LoaderCircle, Pause, RefreshCw, Regex, Search, X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  getLogSnapshot,
  openLogDirectory,
  type LogClearMarker,
  type LogSnapshot,
} from '../services/logService';
import { useClipboardFeedback } from '../hooks/useClipboardFeedback';
import { LogViewerWindow } from './LogViewerWindow';
import type { LogViewerMode } from './logViewerGeometry';
import './LogViewerModal.css';

export type { LogViewerMode } from './logViewerGeometry';

interface LogViewerModalProps {
  mode: LogViewerMode;
  onModeChange: (mode: LogViewerMode) => void;
}
const DEFAULT_LINE_LIMIT = 200;
const MIN_LINE_LIMIT = 20;
const MAX_LINE_LIMIT = 5000;
const POLL_INTERVAL_MS = 1000;

function clampLineLimit(value: number): number {
  if (!Number.isFinite(value)) {
    return DEFAULT_LINE_LIMIT;
  }
  return Math.min(MAX_LINE_LIMIT, Math.max(MIN_LINE_LIMIT, Math.round(value)));
}

export function LogViewerModal({ mode, onModeChange }: LogViewerModalProps) {
  const { t } = useTranslation();
  const open = mode !== 'closed';
  const compact = mode === 'minimized';
  const logsLabel = t('nav.logs');
  const { copy, copied } = useClipboardFeedback();
  const levelOptions = useMemo(
    () => [
      { value: 'ALL', label: t('logViewer.levels.all'), leadingIcon: <ListFilter size={14} aria-hidden="true" /> },
      { value: 'INFO', label: t('logViewer.levels.info') },
      { value: 'WARN', label: t('logViewer.levels.warn') },
      { value: 'ERROR', label: t('logViewer.levels.error') },
    ],
    [t],
  );

  const [lineLimit, setLineLimit] = useState<number>(DEFAULT_LINE_LIMIT);
  const [lineLimitDraft, setLineLimitDraft] = useState<string>(String(DEFAULT_LINE_LIMIT));
  const [selectedFileName, setSelectedFileName] = useState<string>('');
  const [levelFilter, setLevelFilter] = useState<LogLevelFilter>('ALL');
  const [contentFilter, setContentFilter] = useState('');
  const [useRegex, setUseRegex] = useState(false);
  const filterInputRef = useRef<HTMLInputElement>(null);
  const findOnRestore = useRef(false);
  const errorRef = useRef<HTMLParagraphElement>(null);
  const [snapshot, setSnapshot] = useState<LogSnapshot | null>(null);
  // A rolling tail can drop lines on each append. Hold the exact preview while
  // reading earlier entries, and keep receiving the newest snapshot separately.
  const [held, setHeld] = useState<LogSnapshot | null>(null);
  const following = !held;
  const [loading, setLoading] = useState<boolean>(false);
  const [error, setError] = useState<string>('');
  const [snapshotError, setSnapshotError] = useState('');
  const displayedError = error || snapshotError;
  const preview = held ?? snapshot;
  const activeFileName = selectedFileName || preview?.log_file_name || '';
  const activeSnapshot = preview?.log_file_name === activeFileName ? preview : null;
  const visibleRawContent = activeSnapshot?.content ?? '';
  const awaitingSelectedFile = selectedFileName !== '' && !activeSnapshot && !snapshotError;
  const snapshotInFlightRef = useRef(false);
  const refreshWhenIdleRef = useRef<(() => void) | null>(null);
  const snapshotVersionRef = useRef(0);
  const contentRevisionRef = useRef<string | undefined>(undefined);
  const viewRef = useRef<HTMLDivElement>(null);
  const lastScrollTop = useRef(0);
  const clearMarkerRef = useRef<LogClearMarker | null>(null);

  const updatedAt = useMemo(() => {
    if (!activeSnapshot?.modified_at_ms) return null;
    const date = new Date(activeSnapshot.modified_at_ms);
    return Number.isNaN(date.getTime()) ? null : date;
  }, [activeSnapshot?.modified_at_ms]);

  const filtered = useLogContentFilter(open && activeSnapshot !== null, {
    content: visibleRawContent,
    level: levelFilter,
    pattern: contentFilter,
    regex: useRegex,
  }, activeSnapshot?.file_identity);
  const activeFilter = activeSnapshot && filtered.fileIdentity === activeSnapshot.file_identity ? filtered : null;
  const displayedContent = visibleRawContent ? activeFilter?.content ?? '' : '';
  const filterLoading = Boolean(activeSnapshot && (!activeFilter || activeFilter.loading));
  const filterError = activeFilter?.error ? t(`logViewer.search.errors.${activeFilter.error}`) : '';
  const canCopyLogs = activeSnapshot !== null && !filterLoading && !filterError;
  useEffect(() => {
    const input = filterInputRef.current;
    if (filterError && input?.parentElement?.contains(document.activeElement)) {
      input.focus({ preventScroll: true });
      input.scrollIntoView({ block: 'nearest' });
    }
  }, [filterError]);
  useEffect(() => {
    if (displayedError) errorRef.current?.scrollIntoView({ block: 'nearest' });
  }, [displayedError]);

  const applyLineLimit = useCallback(() => {
    const parsed = Number.parseInt(lineLimitDraft.trim(), 10);
    if (!Number.isFinite(parsed)) {
      setLineLimitDraft(String(lineLimit));
      return;
    }
    const next = clampLineLimit(parsed);
    if (lineLimit !== next) setHeld(null);
    setLineLimit(next);
    setLineLimitDraft(String(next));
  }, [lineLimit, lineLimitDraft]);

  const loadSnapshot = useCallback(
    async (showLoading: boolean) => {
      if (snapshotInFlightRef.current) return;
      if (showLoading) { setError(''); setSnapshotError(''); setLoading(true); }
      snapshotInFlightRef.current = true;
      const version = snapshotVersionRef.current;
      try {
        const next = await getLogSnapshot(
          selectedFileName || undefined,
          lineLimit,
          showLoading ? undefined : contentRevisionRef.current,
          clearMarkerRef.current ?? undefined,
        );
        if (version !== snapshotVersionRef.current) return;
        setSnapshot(previous => next.content === null && previous?.file_identity === next.file_identity
          ? { ...next, content: previous.content, preview_truncated: previous.preview_truncated }
          : next);
        setSnapshotError('');
        contentRevisionRef.current = next.content_revision ?? undefined;
        const marker = clearMarkerRef.current;
        if (
          marker &&
          (marker.file_identity !== next.file_identity || next.file_size < marker.offset)
        ) {
          clearMarkerRef.current = null;
        }
      } catch (err) {
        if (version === snapshotVersionRef.current) setSnapshotError(String(err));
      } finally {
        snapshotInFlightRef.current = false;
        if (version === snapshotVersionRef.current) setLoading(false);
        const refreshWhenIdle = refreshWhenIdleRef.current;
        refreshWhenIdleRef.current = null;
        refreshWhenIdle?.();
      }
    },
    [lineLimit, selectedFileName],
  );

  useEffect(() => {
    clearMarkerRef.current = null;
  }, [selectedFileName]);

  useEffect(() => {
    if (mode === 'closed') {
      clearMarkerRef.current = null;
      setHeld(null);
      setSnapshotError('');
      setError('');
      setLoading(false);
    }
  }, [mode]);

  useEffect(() => {
    snapshotVersionRef.current++;
    contentRevisionRef.current = undefined;
    if (!open) {
      return;
    }

    let timer: number | undefined;
    let firstRead = true;
    let disposed = false;
    const refreshIfVisible = () => {
      if (disposed || !isMainWindowContentVisible() || snapshotInFlightRef.current) return;
      void loadSnapshot(firstRead);
      firstRead = false;
    };
    const updatePolling = () => {
      window.clearInterval(timer);
      refreshWhenIdleRef.current = null;
      if (!isMainWindowContentVisible()) return;

      if (snapshotInFlightRef.current) {
        // Resume as soon as the pending native read completes.
        refreshWhenIdleRef.current = refreshIfVisible;
      } else {
        refreshIfVisible();
      }
      timer = window.setInterval(refreshIfVisible, POLL_INTERVAL_MS);
    };
    const unsubscribeVisibility = subscribeMainWindowContentVisibility(updatePolling);
    updatePolling();

    return () => {
      disposed = true;
      window.clearInterval(timer);
      refreshWhenIdleRef.current = null;
      unsubscribeVisibility();
      snapshotVersionRef.current++;
    };
  }, [loadSnapshot, open]);

  useLayoutEffect(() => {
    const view = viewRef.current;
    if (!open || !view || !following) return;
    view.scrollTop = view.scrollHeight;
  }, [displayedContent, following, open]);

  useLayoutEffect(() => {
    const view = viewRef.current;
    if (!open || !view || !following) return;
    // Wrapping and visible height change with window size, even without new logs.
    const observer = new ResizeObserver(() => { view.scrollTop = view.scrollHeight; });
    observer.observe(view);
    return () => observer.disconnect();
  }, [open, following]);

  useLayoutEffect(() => {
    if (findOnRestore.current && filterInputRef.current) {
      findOnRestore.current = false;
      filterInputRef.current.focus();
      filterInputRef.current.select();
    }
  }, [mode]);

  if (mode === 'closed') return null;

  const hasFilter = levelFilter !== 'ALL' || Boolean(contentFilter.trim());
  const hasFilteredOutContent = hasFilter && !displayedContent && Boolean(visibleRawContent.trim());

  const handleClearOutput = () => {
    if (!activeSnapshot) return;
    snapshotVersionRef.current++;
    contentRevisionRef.current = undefined;
    setLoading(false);
    clearMarkerRef.current = {
      file_identity: activeSnapshot.file_identity,
      offset: activeSnapshot.file_size,
    };
    setHeld(null);
    setSnapshot({ ...activeSnapshot, content: '', preview_truncated: false });
    setError('');
  };

  const handleCopy = async (item: 'logs' | 'path') => {
    if (item === 'logs' && !canCopyLogs) return;
    const value = item === 'logs' ? displayedContent : activeSnapshot?.log_file_path;
    if (value == null) return;
    setError('');
    if (await copy(item, value) === false) setError(t('common.copyFailed'));
  };

  const handleOpenDir = async () => {
    setError('');
    try {
      await openLogDirectory();
    } catch (err) {
      setError(String(err));
    }
  };

  const toggleFollow = () => {
    lastScrollTop.current = viewRef.current?.scrollTop ?? 0;
    setHeld(following ? activeSnapshot : null);
  };
  const followLabel = following ? t('logViewer.follow') : t('logViewer.latest');
  const followAction = following ? t('logViewer.pause') : followLabel;
  const filterDescription = [levelFilter !== 'ALL' && levelFilter, contentFilter].filter(Boolean).join(' · ');
  const directory = snapshot?.log_dir_path;
  const openDirectory = t('logViewer.openDirectory');
  const copyPath = copied === 'path' ? t('common.copied') : t('logViewer.copyPath');
  const copyLogs = copied === 'logs' ? t('common.copied') : t('logViewer.copyLogs');
  const busy = loading || awaitingSelectedFile || filterLoading;

  return (
    <LogViewerWindow
      mode={mode}
      onModeChange={onModeChange}
      onFind={() => {
        if (compact) {
          findOnRestore.current = true;
          onModeChange('expanded');
        } else {
          filterInputRef.current?.focus();
          filterInputRef.current?.select();
        }
      }}
      detail={compact ? (
        <>
          <span className="log-viewer-filename" dir="auto" title={activeFileName}>{activeFileName}</span>
          {hasFilter && <span className="log-viewer-filtered" role="img" title={filterDescription} aria-label={filterDescription}>
            <ListFilter size={14} aria-hidden="true" />
          </span>}
        </>
      ) : updatedAt && (
        <time className="log-viewer-updated" dateTime={updatedAt.toISOString()} title={updatedAt.toLocaleString()}>
          {updatedAt.toLocaleTimeString()}
        </time>
      )}
      follow={
        <button type="button" className="workspace-plain-btn log-viewer-follow" aria-pressed={following}
          disabled={!activeSnapshot} title={followAction} aria-label={followLabel} onClick={toggleFollow}>
          {following ? <Pause size={15} aria-hidden="true" /> : <ArrowDownToLine size={15} aria-hidden="true" />}
          <span>{followLabel}</span>
        </button>
      }
    >
      {!compact && (
        <div className="log-viewer-toolbar">
          <SingleSelectDropdown
            variant="compact" className="log-viewer-file" value={activeFileName}
            placeholder={activeFileName || t('logViewer.fileLabel')}
            disabled={!snapshot?.available_files.length}
            options={(snapshot?.available_files ?? []).map(file => ({
              value: file.log_file_name, label: file.log_file_name, title: file.log_file_path,
              leadingIcon: <FileText size={14} aria-hidden="true" />,
            }))}
            menuWidth={320}
            onChange={value => {
              setHeld(null);
              setSelectedFileName(value);
              setError('');
              setSnapshotError('');
            }}
            ariaLabel={t('logViewer.fileLabel')}
          />
          <div className="log-viewer-search">
            {hasFilter && filterLoading
              ? <LoaderCircle size={15} className="spin" aria-label={t('common.loading')} />
              : <Search size={15} aria-hidden="true" />}
            <input ref={filterInputRef} value={contentFilter} maxLength={256}
              placeholder={t('logViewer.search.placeholder')} aria-label={t('logViewer.search.placeholder')}
              aria-invalid={Boolean(filterError)} aria-describedby={filterError ? 'log-filter-error' : undefined}
              onChange={event => setContentFilter(event.target.value)} />
            {contentFilter && (
              <button type="button" className="workspace-icon-btn" title={t('common.clear')} aria-label={t('common.clear')}
                onClick={() => { setContentFilter(''); filterInputRef.current?.focus(); }}>
                <X size={14} aria-hidden="true" />
              </button>
            )}
            <button type="button" className="workspace-icon-btn" title={t('logViewer.search.regex')}
              aria-label={t('logViewer.search.regex')} aria-pressed={useRegex} onClick={() => setUseRegex(value => !value)}>
              <Regex size={15} aria-hidden="true" />
            </button>
          </div>
          <SingleSelectDropdown variant="compact" className="log-viewer-level" value={levelFilter} options={levelOptions}
            menuWidth={152} onChange={value => setLevelFilter(value as LogLevelFilter)}
            ariaLabel={t('logViewer.levelLabel')} />
          <label className="log-viewer-line-limit" title={t('logViewer.lineLimit')}>
            <span>{t('logViewer.lineLimit')}</span>
            <input type="number" aria-label={t('logViewer.lineLimit')} min={MIN_LINE_LIMIT} max={MAX_LINE_LIMIT}
              value={lineLimitDraft} onChange={event => setLineLimitDraft(event.target.value)}
              onBlur={applyLineLimit} onKeyDown={event => { if (event.key === 'Enter') applyLineLimit(); }} />
          </label>
        </div>
      )}

      {(filterError || displayedError || (activeSnapshot?.preview_truncated && visibleRawContent)) && (
        <div className="log-viewer-notices">
          {filterError && <p id="log-filter-error" className="log-viewer-error" role="alert">{filterError}</p>}
          {displayedError && <p ref={errorRef} className="log-viewer-error" role="alert">{displayedError}</p>}
          {activeSnapshot?.preview_truncated && visibleRawContent && (
            <p role="status">{t('logViewer.previewTruncated')}</p>
          )}
        </div>
      )}

      <div
        className="log-viewer-content" ref={viewRef} tabIndex={0} role="region"
        aria-label={logsLabel} aria-busy={busy}
        onScroll={event => {
          const view = event.currentTarget;
          const remaining = view.scrollHeight - view.scrollTop - view.clientHeight;
          // A taller reader can clamp scrollTop to its new end. Only resume on a
          // downward scroll, so maximizing won't discard an earlier preview.
          const movedDown = view.scrollTop > lastScrollTop.current;
          lastScrollTop.current = view.scrollTop;
          if (following && remaining > 12) setHeld(activeSnapshot);
          if (!following && remaining <= 1 && movedDown) setHeld(null);
        }}
      >
        {displayedContent ? (
          <pre dir="ltr">{displayedContent}</pre>
        ) : busy ? (
          <div className="log-viewer-placeholder">{t('common.loading')}</div>
        ) : !filterError && !snapshotError && (
          <div className="log-viewer-placeholder">{hasFilteredOutContent ? t('logViewer.noMatches') : t('common.none')}</div>
        )}
      </div>

      {!compact && (
        <footer className="log-viewer-footer">
          <div className="log-viewer-location">
            <button type="button" className="workspace-plain-btn log-viewer-folder" aria-label={openDirectory}
              title={directory ? [openDirectory, directory].join('\n') : openDirectory} onClick={handleOpenDir}>
              <FolderOpen size={16} aria-hidden="true" />
              <span dir="auto">{directory || openDirectory}</span>
            </button>
            <button type="button" className="workspace-icon-btn" disabled={!activeSnapshot?.log_file_path}
              aria-label={copyPath} title={copyPath} onClick={() => void handleCopy('path')}>
              {copied === 'path' ? <Check size={15} aria-hidden="true" /> : <ClipboardCopy size={15} aria-hidden="true" />}
            </button>
          </div>
          <div className="log-viewer-actions">
            <button type="button" className="workspace-plain-btn" title={t('common.refresh')} aria-label={t('common.refresh')}
              disabled={loading} onClick={() => { setHeld(null); void loadSnapshot(true); }}>
              <RefreshCw size={15} className={loading ? 'spin' : undefined} aria-hidden="true" />
              <span>{t('common.refresh')}</span>
            </button>
            <button type="button" className="workspace-plain-btn" disabled={!activeSnapshot}
              title={t('logViewer.clearOutput')} aria-label={t('logViewer.clearOutput')} onClick={handleClearOutput}>
              <Eraser size={15} aria-hidden="true" />
              <span>{t('logViewer.clearOutput')}</span>
            </button>
            <button type="button" className="workspace-plain-btn log-viewer-copy" disabled={!canCopyLogs}
              title={copyLogs} aria-label={copyLogs} onClick={() => void handleCopy('logs')}>
              {copied === 'logs' ? <Check size={15} aria-hidden="true" /> : <Copy size={15} aria-hidden="true" />}
              <span>{copyLogs}</span>
            </button>
          </div>
        </footer>
      )}
    </LogViewerWindow>
  );
}
