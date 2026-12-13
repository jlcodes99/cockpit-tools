import { SingleSelectDropdown } from './SingleSelectDropdown';
import { useLogContentFilter } from '../hooks/useLogContentFilter';
import { isMainWindowContentVisible, subscribeMainWindowContentVisibility } from '../utils/mainWindowContentVisibility';
import type { LogLevelFilter } from '../utils/logContentFilter';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Copy, FileText, FolderOpen, Minus, RefreshCw, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  getLogSnapshot,
  openLogDirectory,
  type LogClearMarker,
  type LogSnapshot,
} from '../services/logService';
import { useEscClose } from '../hooks/useEscClose';
import './LogViewerModal.css';

export type LogViewerMode = 'closed' | 'expanded' | 'minimized';

interface LogViewerModalProps {
  mode: LogViewerMode;
  onModeChange: (mode: LogViewerMode) => void;
}
const DEFAULT_LINE_LIMIT = 200;
const MIN_LINE_LIMIT = 20;
const MAX_LINE_LIMIT = 5000;
const POLL_INTERVAL_MS = 1000;
const FEEDBACK_DURATION_MS = 1200;
function clampLineLimit(value: number): number {
  if (!Number.isFinite(value)) {
    return DEFAULT_LINE_LIMIT;
  }
  return Math.min(MAX_LINE_LIMIT, Math.max(MIN_LINE_LIMIT, Math.round(value)));
}

export function LogViewerModal({ mode, onModeChange }: LogViewerModalProps) {
  const { t } = useTranslation();
  const open = mode === 'expanded';
  const onClose = () => onModeChange('closed');
  useEscClose(open, onClose);
  const logsLabel = t('manual.dataPrivacy.keywords.5', '日志');
  const logDirLabel = t('manual.dataPrivacy.keywords.6', '日志目录');
  const levelOptions: Array<{ value: LogLevelFilter; label: string }> = useMemo(
    () => [
      { value: 'ALL', label: t('logViewer.levels.all', '全部') },
      { value: 'INFO', label: t('logViewer.levels.info', 'INFO') },
      { value: 'WARN', label: t('logViewer.levels.warn', 'WARN') },
      { value: 'ERROR', label: t('logViewer.levels.error', 'ERROR') },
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
  const errorRef = useRef<HTMLParagraphElement>(null);
  const [snapshot, setSnapshot] = useState<LogSnapshot | null>(null);
  const [visibleRawContent, setVisibleRawContent] = useState<string>('');
  const [loading, setLoading] = useState<boolean>(false);
  const [error, setError] = useState<string>('');
  const [snapshotError, setSnapshotError] = useState('');
  const displayedError = error || snapshotError;
  const activeFileName = selectedFileName || snapshot?.log_file_name || '';
  const activeSnapshot = snapshot?.log_file_name === activeFileName ? snapshot : null;
  const awaitingSelectedFile = selectedFileName !== '' && !activeSnapshot && !snapshotError;
  const snapshotInFlightRef = useRef(false);
  const refreshWhenIdleRef = useRef<(() => void) | null>(null);
  const snapshotVersionRef = useRef(0);
  const contentRevisionRef = useRef<string | undefined>(undefined);
  const [copied, setCopied] = useState<boolean>(false);
  const [pathCopied, setPathCopied] = useState<boolean>(false);

  const viewRef = useRef<HTMLDivElement>(null);
  const minimizeButtonRef = useRef<HTMLButtonElement>(null);
  const restoreButtonRef = useRef<HTMLButtonElement>(null);
  const minimizedScrollTopRef = useRef<number | null>(null);
  const shouldStickToBottomRef = useRef<boolean>(true);
  const clearMarkerRef = useRef<LogClearMarker | null>(null);

  const updatedAtText = useMemo(() => {
    if (!activeSnapshot?.modified_at_ms) {
      return '-';
    }
    const date = new Date(activeSnapshot.modified_at_ms);
    if (Number.isNaN(date.getTime())) {
      return '-';
    }
    return date.toLocaleString();
  }, [activeSnapshot?.modified_at_ms]);

  const filtered = useLogContentFilter(open && activeSnapshot !== null, {
    content: activeSnapshot ? visibleRawContent : '',
    level: levelFilter,
    pattern: contentFilter,
    regex: useRegex,
  }, activeSnapshot?.file_identity);
  const activeFilter = activeSnapshot && filtered.fileIdentity === activeSnapshot.file_identity ? filtered : null;
  const displayedContent = activeFilter?.content ?? '';
  const filterLoading = Boolean(activeSnapshot && (!activeFilter || activeFilter.loading));
  const filterError = activeFilter?.error ? t(`logViewer.search.errors.${activeFilter.error}`) : '';
  const canCopyLogs = activeSnapshot !== null && !filterLoading && !filterError;
  useEffect(() => {
    if (filterError) { filterInputRef.current?.focus(); filterInputRef.current?.scrollIntoView({ block: 'nearest' }); }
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
        setSnapshot(previous => next.content !== null ? next : {
          ...next,
          preview_truncated: previous?.preview_truncated ?? null,
        });
        setSnapshotError('');
        contentRevisionRef.current = next.content_revision ?? undefined;
        const marker = clearMarkerRef.current;
        if (
          marker &&
          (marker.file_identity !== next.file_identity || next.file_size < marker.offset)
        ) {
          clearMarkerRef.current = null;
        }
        if (next.content !== null) setVisibleRawContent(next.content);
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
      minimizedScrollTopRef.current = null;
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

  useEffect(() => {
    if (!open) {
      return;
    }

    const view = viewRef.current;
    if (!view || !shouldStickToBottomRef.current) {
      return;
    }
    view.scrollTop = view.scrollHeight;
  }, [displayedContent, open]);

  useLayoutEffect(() => {
    if (mode === 'minimized') {
      restoreButtonRef.current?.focus({ preventScroll: true });
    } else if (mode === 'expanded' && minimizedScrollTopRef.current !== null) {
      const view = viewRef.current;
      if (view) {
        view.scrollTop = shouldStickToBottomRef.current ? view.scrollHeight : minimizedScrollTopRef.current;
      }
      minimizedScrollTopRef.current = null;
      minimizeButtonRef.current?.focus({ preventScroll: true });
    }
  }, [mode]);

  if (mode === 'minimized') {
    return (
      <button
        ref={restoreButtonRef}
        type="button"
        className="btn btn-secondary log-viewer-restore"
        aria-haspopup="dialog"
        onClick={() => onModeChange('expanded')}
      >
        <FileText size={16} aria-hidden="true" />
        <span title={logsLabel}>{logsLabel}</span>
      </button>
    );
  }

  if (mode === 'closed') {
    return null;
  }

  const hasFilteredOutContent =
    activeSnapshot !== null &&
    (levelFilter !== 'ALL' || Boolean(contentFilter.trim())) &&
    visibleRawContent.trim().length > 0 &&
    displayedContent.trim().length === 0;

  const handleClearOutput = () => {
    if (!activeSnapshot) return;
    snapshotVersionRef.current++;
    contentRevisionRef.current = undefined;
    setLoading(false);
    clearMarkerRef.current = {
      file_identity: activeSnapshot.file_identity,
      offset: activeSnapshot.file_size,
    };
    setVisibleRawContent('');
    setError('');
  };

  const handleCopyLogs = async () => {
    if (!canCopyLogs) return;
    setError('');
    try {
      await navigator.clipboard.writeText(displayedContent);
      setCopied(true);
      window.setTimeout(() => setCopied(false), FEEDBACK_DURATION_MS);
    } catch (err) {
      setError(String(err));
    }
  };

  const handleCopyPath = async () => {
    if (!activeSnapshot?.log_file_path) return;
    setError('');
    try {
      await navigator.clipboard.writeText(activeSnapshot.log_file_path);
      setPathCopied(true);
      window.setTimeout(() => setPathCopied(false), FEEDBACK_DURATION_MS);
    } catch (err) {
      setError(String(err));
    }
  };

  const handleOpenDir = async () => {
    setError('');
    try {
      await openLogDirectory();
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <div className="modal-overlay log-viewer-overlay">
      <div className="modal log-viewer-modal" role="dialog" aria-modal="true" aria-labelledby="log-viewer-title" onClick={(event) => event.stopPropagation()}>
        <div className="modal-header log-viewer-header">
          <div className="log-viewer-heading">
            <h2 id="log-viewer-title">{logsLabel}</h2>
            <div className="log-viewer-meta">
              {snapshot?.log_dir_path && (
                <div className="log-viewer-meta-item">
                  <FolderOpen size={14} aria-hidden="true" />
                  <span className="log-viewer-path-text" title={snapshot.log_dir_path}>{snapshot.log_dir_path}</span>
                </div>
              )}
              {updatedAtText !== '-' && (
                <div className="log-viewer-meta-item">
                  <RefreshCw size={14} aria-hidden="true" />
                  <span className="log-viewer-path-text" title={updatedAtText}>{updatedAtText}</span>
                </div>
              )}
            </div>
          </div>
          <div className="log-viewer-window-actions">
            <button
              ref={minimizeButtonRef}
              type="button"
              className="btn btn-ghost log-viewer-minimize"
              title={t('common.windowMinimize')}
              aria-label={t('common.windowMinimize')}
              onClick={() => {
                minimizedScrollTopRef.current = viewRef.current?.scrollTop ?? 0;
                onModeChange('minimized');
              }}
            >
              <Minus size={16} aria-hidden="true" />
            </button>
            <button type="button" className="modal-close" onClick={onClose} aria-label={t('common.close', '关闭')}>
              <X size={16} />
            </button>
          </div>
        </div>

        <div className="modal-body log-viewer-body">
          <div className="log-viewer-toolbar">
            <div className="log-viewer-file-item" title={activeFileName || undefined}>
              <FileText size={14} aria-hidden="true" />
              {snapshot?.available_files?.length ? (
                <SingleSelectDropdown variant="compact" className="log-viewer-dropdown" value={activeFileName}
                  options={snapshot.available_files.map((file) => ({ value: file.log_file_name, label: file.log_file_name }))}
                  onChange={(value) => { setSelectedFileName(value); setError(''); setSnapshotError(''); }}
                  ariaLabel={t('logViewer.fileLabel')} />
              ) : (
                <span className="log-viewer-path-text">-</span>
              )}
            </div>
            <div className="log-viewer-filters">
              <div className="log-viewer-filter-wrap">
                <span className="log-viewer-line-limit-label">
                  {t('logViewer.levelLabel', '级别')}
                </span>
                <SingleSelectDropdown variant="compact" className="log-viewer-dropdown" value={levelFilter} options={levelOptions}
                  onChange={(value) => setLevelFilter(value as LogLevelFilter)}
                  ariaLabel={t('logViewer.levelLabel')} />
              </div>
              <div className="log-viewer-line-limit-wrap">
                <span className="log-viewer-line-limit-label">
                  {t('pagination.perPage', { count: lineLimit, defaultValue: '{{count}} / page' })}
                </span>
                <input
                  className="log-viewer-line-limit-input"
                  type="number"
                  aria-label={t('pagination.perPage', { count: lineLimit, defaultValue: '{{count}} / page' })}
                  min={MIN_LINE_LIMIT}
                  max={MAX_LINE_LIMIT}
                  value={lineLimitDraft}
                  onChange={(event) => setLineLimitDraft(event.target.value)}
                  onBlur={applyLineLimit}
                  onKeyDown={(event) => {
                    if (event.key === 'Enter') {
                      applyLineLimit();
                    }
                  }}
                />
              </div>
            </div>
          </div>

          <div className="log-viewer-search">
            <input ref={filterInputRef} className={`log-viewer-search-input${filterError ? ' has-error' : ''}`}
              value={contentFilter} maxLength={256} placeholder={t('logViewer.search.placeholder')}
              aria-label={t('logViewer.search.placeholder')} aria-invalid={Boolean(filterError)}
              aria-describedby={filterError ? 'log-filter-error' : undefined}
              onChange={(event) => setContentFilter(event.target.value)} />
            <button type="button" className="btn btn-secondary" aria-pressed={useRegex}
              onClick={() => setUseRegex((value) => !value)}>{t('logViewer.search.regex')}</button>
            <button type="button" className="btn btn-ghost" disabled={!contentFilter}
              onClick={() => setContentFilter('')}>{t('common.clear')}</button>
            {filterLoading ? <span className="log-viewer-search-status">{t('common.loading')}</span> : null}
            {filterError ? <p id="log-filter-error" className="log-viewer-error" role="alert">{filterError}</p> : null}
          </div>

          {activeSnapshot?.preview_truncated && visibleRawContent && (
            <div className="log-viewer-search-status" role="status">{t('logViewer.previewTruncated')}</div>
          )}
          <div
            className="log-viewer-content"
            ref={viewRef}
            tabIndex={0}
            role="region"
            aria-label={logsLabel}
            onScroll={(event) => {
              const target = event.currentTarget;
              const bottomDistance = target.scrollHeight - target.scrollTop - target.clientHeight;
              shouldStickToBottomRef.current = bottomDistance <= 24;
            }}
          >
            {(loading || awaitingSelectedFile || filterLoading) && !displayedContent ? (
              <div className="log-viewer-placeholder">{t('common.loading', '加载中...')}</div>
            ) : displayedContent ? (
              <pre>{displayedContent}</pre>
            ) : (
              <div className="log-viewer-placeholder">
                {hasFilteredOutContent
                  ? t('logViewer.noMatches', '当前筛选下无匹配日志')
                  : t('common.none', '暂无')}
              </div>
            )}
          </div>

          {displayedError ? <p ref={errorRef} role="alert" className="log-viewer-error">{displayedError}</p> : null}
        </div>

        <div className="modal-footer log-viewer-footer">
          <button className="btn btn-ghost" onClick={onClose}>
            {t('common.close', '关闭')}
          </button>
          <button className="btn btn-secondary" onClick={() => void loadSnapshot(true)}>
            {t('common.refresh', '刷新')}
          </button>
          <button className="btn btn-secondary" disabled={!activeSnapshot} onClick={handleClearOutput}>
            {t('breakout.historyClear', '清空')}
          </button>
          <button className="btn btn-secondary" onClick={handleOpenDir}>
            {t('common.open', '打开')} {logDirLabel}
          </button>
          <button className="btn btn-secondary" disabled={!activeSnapshot?.log_file_path} onClick={() => void handleCopyPath()}>
            {pathCopied
              ? t('common.success', '成功')
              : `${t('common.copy', '复制')} ${t('error.fileCorrupted.filePath', '文件位置')}`}
          </button>
          <button className="btn btn-primary" disabled={!canCopyLogs} onClick={() => void handleCopyLogs()}>
            <Copy size={14} />
            {copied ? t('common.success', '成功') : `${t('common.copy', '复制')} ${logsLabel}`}
          </button>
        </div>
      </div>
    </div>
  );
}
