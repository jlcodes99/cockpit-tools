import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import { SessionNavigator } from '../workspace/features/SessionNavigator';
import { useTranslation } from 'react-i18next';
import { open } from '@tauri-apps/plugin-dialog';
import {
  ChevronDown,
  ChevronRight,
  Copy,
  Check,
  Folder,
  RefreshCw,
  Search,
  X,
} from 'lucide-react';
import { SingleSelectDropdown, type SingleSelectOption } from '../SingleSelectDropdown';
import { ModalErrorMessage } from '../ModalErrorMessage';
import type {
  CodebuddySessionRecord,
  CodebuddySessionPlatform,
  CodebuddySessionLocation,
} from '../../services/codebuddySessionService';
import * as sessionService from '../../services/codebuddySessionService';
import type { CodebuddySuiteAccountBase } from '../../types/codebuddy-suite';
import { getAccountDisplayName } from '../../utils/codebuddy-suite/quota-model';
import {
  buildSessionGroups,
  formatRelativeTime,
  resolveGroupLabel,
  formatConversationId,
} from '../../utils/sessionHelpers';

// ---------------------------------------------------------------------------
// Local helpers
// ---------------------------------------------------------------------------

function formatUserId(id: string): string {
  if (id.length <= 12) return id;
  return `${id.slice(0, 8)}...${id.slice(-4)}`;
}

function formatCwdDisplay(cwd: string): string {
  const normalized = cwd.replace(/\\/g, '/').replace(/\/$/, '');
  if (normalized.length <= 45) return normalized;
  const parts = normalized.split('/').filter(Boolean);
  if (parts.length <= 2) return normalized;
  return `/${parts[0]}/.../${parts.slice(-2).join('/')}`;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

interface Props {
  platform: CodebuddySessionPlatform;
  accounts?: CodebuddySuiteAccountBase[];
}

const rebindText = 'codebuddy.sessionManager.rebind';

type CopyFeedback = { id: string; status: 'pending' | 'copied' | 'failed' };

export function CodebuddySessionManager({ platform, accounts = [] }: Props) {
  const { t, i18n } = useTranslation();
  const rebindFormId = useId();
  const language = i18n.resolvedLanguage || i18n.language;
  const relativeTime = useMemo(
    () => new Intl.RelativeTimeFormat(language, { style: 'short' }),
    [language],
  );
  const unknownTime = t('codebuddy.sessionManager.unknownTime');

  // userId → displayName map
  const userIdMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const acc of accounts) {
      if (acc.uid) map.set(acc.uid, getAccountDisplayName(acc));
    }
    return map;
  }, [accounts]);

  const resolveUserName = useCallback(
    (userId: string): string => userIdMap.get(userId) || formatUserId(userId),
    [userIdMap],
  );

  // Data
  const [sessions, setSessions] = useState<CodebuddySessionRecord[]>([]);
  const [expandedGroups, setExpandedGroups] = useState<string[]>([]);
  const folderHeadings = useRef(new Map<string, HTMLButtonElement>());

  // Filter — keywordInput is the immediate input value; keyword is debounced
  const [keywordInput, setKeywordInput] = useState('');
  const [keyword, setKeyword] = useState('');
  const [statusFilter, setStatusFilter] = useState('');

  // UI state
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [copyFeedback, setCopyFeedback] = useState<CopyFeedback | null>(null);
  const [rebind, setRebind] = useState<{
    cwd: string;
    instances: CodebuddySessionLocation[];
    instanceId: string;
    destination: string;
  } | null>(null);
  const [rebindError, setRebindError] = useState<string | null>(null);
  const [rebindMessage, setRebindMessage] = useState<string | null>(null);
  const [rebinding, setRebinding] = useState(false);
  const rebindPending = useRef(false);

  const statusOptions = useMemo<SingleSelectOption[]>(
    () => [
      {
        value: '',
        label: t('codebuddy.sessionManager.statusAll'),
      },
      {
        value: 'Completed',
        label: t('codebuddy.sessionManager.statusCompleted'),
      },
      {
        value: 'InProgress',
        label: t('codebuddy.sessionManager.statusInProgress'),
      },
    ],
    [t],
  );

  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingCopyRef = useRef<symbol | null>(null);
  const copyTimerRef = useRef<number | null>(null);
  const loadVersion = useRef(0);

  // Cleanup timers on unmount
  useEffect(() => {
    return () => {
      if (debounceRef.current) clearTimeout(debounceRef.current);
      pendingCopyRef.current = null;
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  // Derived
  const groupedSessions = useMemo(() => buildSessionGroups(sessions), [sessions]);
  const copiedId = copyFeedback?.status === 'copied' ? copyFeedback.id : null;
  const failedCopyId = copyFeedback?.status === 'failed' ? copyFeedback.id : null;

  // ---------------------------------------------------------------------------
  // Debounced keyword
  // ---------------------------------------------------------------------------

  const handleKeywordChange = useCallback((value: string) => {
    setKeywordInput(value);
    if (debounceRef.current) clearTimeout(debounceRef.current);
    debounceRef.current = setTimeout(() => setKeyword(value), 300);
  }, []);

  const handleClearKeyword = useCallback(() => {
    if (debounceRef.current) clearTimeout(debounceRef.current);
    setKeywordInput('');
    setKeyword('');
  }, []);

  // ---------------------------------------------------------------------------
  // Data loading
  // ---------------------------------------------------------------------------

  const loadSessions = useCallback(async () => {
    const version = ++loadVersion.current;
    setLoading(true);
    setLoadError(null);
    try {
      const result = await sessionService.codebuddyListSessionOverview(platform, {
        keyword: keyword || undefined,
        status: statusFilter || undefined,
      });
      if (version === loadVersion.current) {
        setSessions(result.sessions);
        if (result.warnings.length > 0) setLoadError(result.warnings.join('\n'));
      }
    } catch (error) {
      if (version === loadVersion.current) setLoadError(String(error));
    } finally {
      if (version === loadVersion.current) setLoading(false);
    }
  }, [platform, keyword, statusFilter]);

  useEffect(() => {
    void loadSessions();
    return () => { loadVersion.current += 1; };
  }, [loadSessions]);

  // ---------------------------------------------------------------------------
  // Helpers
  // ---------------------------------------------------------------------------

  const toggleGroupExpanded = useCallback((cwd: string) => {
    setExpandedGroups((prev) =>
      prev.includes(cwd) ? prev.filter((x) => x !== cwd) : [...prev, cwd],
    );
  }, []);

  async function handleCopyId(id: string) {
    if (pendingCopyRef.current !== null) return;
    const request = Symbol();
    pendingCopyRef.current = request;
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = null;
    }
    setCopyFeedback({ id, status: 'pending' });

    let status: 'copied' | 'failed' = 'copied';
    try {
      await navigator.clipboard.writeText(id);
    } catch {
      status = 'failed';
    }

    if (pendingCopyRef.current !== request) return;
    pendingCopyRef.current = null;
    setCopyFeedback({ id, status });
    if (status === 'copied') {
      copyTimerRef.current = window.setTimeout(() => {
        setCopyFeedback(null);
        copyTimerRef.current = null;
      }, 1200);
    }
  }

  const selectWorkspace = async () => {
    if (!rebind || rebindPending.current) return;
    setRebindError(null);
    try {
      const path = await open({ directory: true, multiple: false });
      if (typeof path === 'string') {
        setRebind((current) => current === rebind ? { ...rebind, destination: path } : current);
      }
    } catch (error) {
      setRebindError(String(error));
    }
  };

  const applyRebind = async () => {
    if (!rebind?.destination || rebindPending.current) return;
    rebindPending.current = true;
    setRebinding(true);
    setRebindError(null);
    try {
      const count = await sessionService.workbuddyRebindWorkspace(rebind.instanceId, rebind.cwd, rebind.destination);
      if (count === 0) {
        setRebindError(t(`${rebindText}.noSessions`));
        return;
      }
      setRebindMessage(t(`${rebindText}.success`, { count }));
      setRebind(null);
      await loadSessions();
    } catch (error) {
      setRebindError(String(error));
    } finally {
      rebindPending.current = false;
      setRebinding(false);
    }
  };

  return (
    <div className="codex-session-manager codebuddy-session-manager">
      {/* Search & Filter row */}
      <div className="codex-session-manager__header">
        <div className="codex-session-manager__search">
          <label className="codex-session-search-field">
            <div className="codex-session-search-field__control">
              <Search size={14} />
              <input
                type="text"
                aria-label={t('codebuddy.sessionManager.searchPlaceholder')}
                value={keywordInput}
                onChange={(e) => handleKeywordChange(e.target.value)}
                placeholder={t('codebuddy.sessionManager.searchPlaceholder')}
              />
            </div>
          </label>
          <button
            className="btn btn-secondary codex-session-manager__search-button"
            type="button"
            onClick={handleClearKeyword}
            disabled={!keywordInput}
          >
            <X size={14} />
            {t('codex.sessionManager.search.clear', '清空')}
          </button>
          <SingleSelectDropdown
            className="codex-session-manager__kind-filter"
            value={statusFilter}
            options={statusOptions}
            onChange={setStatusFilter}
            ariaLabel={t('codebuddy.sessionManager.statusFilter')}
            menuWidth={160}
            menuMaxHeight={220}
          />
        </div>

        <div className="codex-session-manager__actions">
          <button
            className="codex-session-manager__action-button btn btn-secondary"
            type="button"
            onClick={loadSessions}
            disabled={loading}
            title={t('common.refresh')}
            aria-label={t('common.refresh')}
          >
            <RefreshCw size={14} />
          </button>
        </div>
      </div>

      <SessionNavigator groups={groupedSessions} headings={folderHeadings}
              expanded={expandedGroups} setExpanded={setExpandedGroups} resolveLabel={resolveGroupLabel} />
      {/* Session list */}
      <div className="codex-session-manager__list">
        <ModalErrorMessage message={loadError ? t('messages.actionFailed', { action: t('common.refresh'), error: loadError }) : null} />
        {rebindMessage && <p role="status">{rebindMessage}</p>}
        {loading && sessions.length === 0 && (
          <div className="codex-session-manager__empty">
            {t('common.loading', '加载中...')}
          </div>
        )}
        {!loading && !loadError && sessions.length === 0 && (
          <div className="codex-session-manager__empty">
            {keyword || statusFilter
              ? t('codebuddy.sessionManager.noMatching')
              : t('codebuddy.sessionManager.noSessions')}
          </div>
        )}
        {groupedSessions.map((group) => {
          const isExpanded = expandedGroups.includes(group.cwd);
          const instances = platform === 'workbuddy'
            ? [...new Map(group.sessions.flatMap((session) => session.locations
              .filter((location) => location.local)
              .map((location) => [location.instanceId, location] as const))).values()]
            : [];

          return (
            <div key={group.cwd} className="codex-session-folder">
              {/* Group header */}
              <div className="codex-session-folder__row">
                <div className="codex-session-folder__left">
                  <button
                    type="button" className="codex-session-folder__expand"
                    aria-expanded={isExpanded}
                    aria-label={`${isExpanded ? t('common.collapse') : t('common.expand')} · ${resolveGroupLabel(group.cwd)}`}
                    onClick={() => toggleGroupExpanded(group.cwd)}
                  >
                    {isExpanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
                  </button>
                  <Folder size={14} className="codex-session-folder__icon" />
                  <button type="button" className="codex-session-folder__label" aria-expanded={isExpanded}
                    ref={node => {
                        if (node) folderHeadings.current.set(group.cwd, node);
                        else folderHeadings.current.delete(group.cwd);
                      }} title={group.cwd} onClick={() => toggleGroupExpanded(group.cwd)}>
                    {resolveGroupLabel(group.cwd)}
                  </button>
                  <span className="codex-session-group__count">{group.sessions.length}</span>
                </div>
                {group.cwd && instances.length > 0 && (
                  <button
                    type="button"
                    className="btn btn-secondary"
                    disabled={rebinding}
                    aria-expanded={rebind?.cwd === group.cwd}
                    aria-controls={rebind?.cwd === group.cwd ? rebindFormId : undefined}
                    onClick={() => {
                      setRebindError(null);
                      setRebindMessage(null);
                      setRebind({ cwd: group.cwd, instances, instanceId: instances[0].instanceId, destination: '' });
                    }}
                  >
                    {t(`${rebindText}.title`)}
                  </button>
                )}
                <span className="codex-session-folder__time">
                  {formatRelativeTime(group.latestUpdatedAt, relativeTime, unknownTime)}
                </span>
              </div>

              {rebind?.cwd === group.cwd && (
                <form id={rebindFormId} aria-label={t(`${rebindText}.title`)} className="workbuddy-workspace-rebind" onSubmit={(event) => { event.preventDefault(); void applyRebind(); }}>
                  <strong>{t(`${rebindText}.title`)}</strong>
                  <span className="workbuddy-workspace-rebind__path">{rebind.cwd}</span>
                  <span>{t(`${rebindText}.scope`)}</span>
                  {rebind.instances.length > 1 ? (
                    <SingleSelectDropdown
                      value={rebind.instanceId}
                      options={rebind.instances.map(({ instanceId, instanceName }) => ({ value: instanceId, label: instanceName }))}
                      onChange={(instanceId) => setRebind({ ...rebind, instanceId })}
                      disabled={rebinding}
                      ariaLabel={t(`${rebindText}.instance`)}
                    />
                  ) : <span>{rebind.instances[0].instanceName}</span>}
                  {rebind.destination && <span className="workbuddy-workspace-rebind__path">{rebind.destination}</span>}
                  <ModalErrorMessage message={rebindError} />
                  <div className="workbuddy-workspace-rebind__actions">
                    <button className="btn btn-secondary" type="button" onClick={selectWorkspace} disabled={rebinding}>
                      {t(`${rebindText}.choose`)}
                    </button>
                    <button className="btn btn-secondary" type="button" onClick={() => setRebind(null)} disabled={rebinding}>
                      {t('common.cancel')}
                    </button>
                    <button className="btn btn-primary" type="submit" disabled={rebinding || !rebind.destination}>
                      {t(`${rebindText}.apply`)}
                    </button>
                  </div>
                </form>
              )}

              {/* Expanded sessions */}
              {isExpanded && (
                <div className="codex-session-folder__children">
                  {group.sessions.map((session) => (
                    <div key={session.conversationId} className="codex-session-row">
                      <div className="codex-session-row__left">
                        <div className="codex-session-row__content">
                          <span className="codex-session-row__title">
                            {session.title || t('codebuddy.sessionManager.untitled')}
                          </span>
                          {session.locations.length > 0 && (
                            <span className="codex-session-row__meta">
                              {session.locations.map((loc, idx) => (
                                <span key={idx} className="codex-session-location">
                                  {loc.instanceName}
                                </span>
                              ))}
                            </span>
                          )}
                          {failedCopyId === session.conversationId ? (
                            <>
                              <span role="alert" className="codebuddy-session-copy-error">
                                {t('common.shared.export.copyFailed')}
                              </span>
                              <input
                                type="text"
                                dir="ltr"
                                className="codebuddy-session-copy-value"
                                aria-label={t('codebuddy.sessionManager.labels.session')}
                                title={session.conversationId}
                                value={session.conversationId}
                                readOnly
                                spellCheck={false}
                                onFocus={(event) => event.currentTarget.select()}
                              />
                            </>
                          ) : (
                            <span className="codex-session-row__meta codex-session-row__session-id" title={session.conversationId}>
                              {t('codebuddy.sessionManager.labels.session')}: {formatConversationId(session.conversationId)}
                            </span>
                          )}
                          {session.userId && (
                            <span className="codex-session-row__meta codex-session-row__session-id codex-session-row__user" title={session.userId}>
                              {t('codebuddy.sessionManager.labels.user')}: {resolveUserName(session.userId)}
                            </span>
                          )}
                          <span className="codex-session-row__meta codex-session-row__cwd" title={session.cwd}>
                            {t('codebuddy.sessionManager.labels.dir')}: {formatCwdDisplay(session.cwd)}
                          </span>
                        </div>
                      </div>
                      <div className="codex-session-row__right">
                        <span className="codex-session-row__status-badge">
                          {statusOptions.find((option) => option.value && option.value === session.status)?.label ?? session.status}
                        </span>
                        <button
                          type="button"
                          className={`codex-session-row__copy-button${copiedId === session.conversationId ? ' is-copied' : ''}`}
                          onClick={() => void handleCopyId(session.conversationId)}
                          aria-disabled={copyFeedback?.status === 'pending'}
                          aria-label={t(copiedId === session.conversationId ? 'common.copied' : 'codex.sessionManager.actions.copySessionId')}
                          title={session.conversationId}
                        >
                          {copiedId === session.conversationId ? <Check size={12} /> : <Copy size={12} />}
                        </button>
                        <span className="codex-session-row__time">
                          {formatRelativeTime(session.updatedAt, relativeTime, unknownTime)}
                        </span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
