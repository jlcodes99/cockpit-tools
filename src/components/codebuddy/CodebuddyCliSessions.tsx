import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, ChevronDown, ChevronRight, Copy, Folder, LoaderCircle, RefreshCw, Search, Terminal, X } from 'lucide-react';
import { CliAccountPicker, type CliMask } from './CodebuddyCliManagement';
import { CodebuddyCliLauncher } from './CodebuddyCliLauncher';
import { SessionNavigator } from '../workspace/features/SessionNavigator';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { buildSessionGroups, formatConversationId, formatRelativeTime, resolveGroupLabel } from '../../utils/sessionHelpers';
import { listCliSessions, syncCliSessions, type CodebuddyCliSession, type CodebuddyCliSessionPage } from '../../services/codebuddyCliService';
import type { CodebuddyCliLogin } from '../../stores/useCodebuddyCliLoginStore';
import '../../styles/pages/codex-session-manager.css';

type Props = {
  accounts: CodebuddyCliLogin[];
  mask: CliMask;
  loading: boolean;
  onAccounts: () => void;
};

export function CodebuddyCliSessions({ accounts, loading, mask, onAccounts }: Props) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState('');
  const account = accounts.find(row => row.id === selected) ?? accounts[0];
  if (!account) return <div className="empty-state"><Terminal size={40} />
    {loading ? <p role="status">{t('common.loading')}</p> : <>
      <p>{t('codebuddyCliLogin.description')}</p>
      <button type="button" className="btn btn-primary" onClick={onAccounts}>{t('overview.title')}</button>
    </>}
  </div>;
  // Remount the list when switching accounts so even a late read for the old
  // account cannot render its titles, paths, actions or selection in this view.
  return <ProjectSessions key={account.id} account={account} mask={mask} accounts={accounts} setSelected={setSelected} />;
}

function ProjectSessions({ account, accounts, setSelected, mask }: Pick<Props, 'accounts' | 'mask'> & {
  account: CodebuddyCliLogin; setSelected: (value: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const [unavailable, setUnavailable] = useState(false);
  const [input, setInput] = useState('');
  const [query, setQuery] = useState('');
  const [page, setPage] = useState(0);
  const [records, setRecords] = useState<CodebuddyCliSessionPage>();
  const [reading, setReading] = useState(true);
  const [syncing, setSyncing] = useState(true);
  const [revision, setRevision] = useState(0);
  const [reload, setReload] = useState(0);
  const [readError, setReadError] = useState(false);
  const [syncError, setSyncError] = useState(false);
  const [launch, setLaunch] = useState<CodebuddyCliSession>();
  const [expanded, setExpanded] = useState<string[]>([]);
  const [copied, setCopied] = useState('');
  const [failed, setFailed] = useState('');
  const headings = useRef(new Map<string, HTMLButtonElement>());
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const date = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' });
  const relative = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });
  const relativeTime = (at: number) => formatRelativeTime(at, relative, t('codebuddy.sessionManager.unknownTime'));

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setQuery(input.trim());
      setPage(0);
    }, 220);
    return () => window.clearTimeout(timer);
  }, [input]);
  useEffect(() => {
    let active = true;
    setReadError(false);
    setReading(true);
    void listCliSessions(account.id, query, page, unavailable).then(value => {
      if (!active) return;
      if (!value.items.length && page > 0) setPage(page - 1);
      else setRecords(value);
    }, () => { if (active) setReadError(true); })
      .finally(() => { if (active) setReading(false); });
    return () => { active = false; };
  }, [account.id, query, page, revision, unavailable]);
  useEffect(() => {
    let active = true;
    setSyncError(false);
    setSyncing(true);
    void syncCliSessions(account.id, reload > 0)
      .then(() => { if (active) setRevision(previous => previous + 1); },
        () => { if (active) setSyncError(true); })
      .finally(() => { if (active) setSyncing(false); });
    return () => { active = false; };
  }, [account.id, reload]);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(''), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const groups = useMemo(() => buildSessionGroups((records?.items ?? []).map(row => ({
    ...row, cwd: row.workingDir,
  }))), [records]);
  const toggle = (cwd: string) => setExpanded(previous => previous.includes(cwd)
    ? previous.filter(name => name !== cwd) : [...previous, cwd]);
  const copy = async (id: string) => {
    setFailed('');
    try { await navigator.clipboard.writeText(id); setCopied(id); }
    catch { setFailed(id); }
  };
  const switchScope = (next: boolean) => {
    setUnavailable(next);
    setRecords(undefined);
    setExpanded([]);
    setInput('');
    setQuery('');
    setPage(0);
    setReading(true);
  };
  const busy = reading || syncing;
  return <div className="codex-session-manager codebuddy-session-manager cb-cli-sessions">
    <div className="codex-session-manager__header">
      <div className="codex-session-manager__search">
        <label className="codex-session-search-field">
          <span className="codex-session-search-field__control">
            <Search size={15} aria-hidden="true" />
            <input value={input} aria-label={t('codebuddy.sessionManager.searchPlaceholder')}
              placeholder={t('codebuddy.sessionManager.searchPlaceholder')} onChange={e => setInput(e.target.value)} />
          </span>
        </label>
        <button type="button" disabled={!input} className="btn btn-secondary codex-session-manager__search-button"
          onClick={() => setInput('')}><X size={14} />{t('codex.sessionManager.search.clear')}</button>
        <CliAccountPicker accounts={accounts} selected={account.id} mask={mask} onChange={setSelected} />
      </div>
      <div className="codex-session-manager__actions">
        {(unavailable || !!records?.unavailable) &&
          <button type="button" className="btn btn-secondary cb-cli-scope" aria-pressed={unavailable}
            onClick={() => switchScope(!unavailable)}>
            {unavailable ? t('codebuddyCliLogin.available') : t('codebuddyCliLogin.detached', { count: records?.unavailable })}
          </button>}
        <button type="button" className="btn btn-secondary codex-session-manager__action-button"
          aria-label={t('common.refresh')} title={t('common.refresh')} onClick={() => setReload(reload + 1)} disabled={busy}>
          <RefreshCw size={14} className={busy ? 'spin' : ''} />
        </button>
      </div>
    </div>
    {unavailable && <p className="cb-cli-muted">{t('codebuddyCliLogin.copyHelp')}</p>}
    <ModalErrorMessage message={syncError || readError ? t('codebuddyCli.errors.sessionReadFailed') : null} />
    {records?.indexed && <SessionNavigator groups={groups} expanded={expanded} mask={mask}
      setExpanded={setExpanded} headings={headings} resolveLabel={resolveGroupLabel} />}
    <div className="codex-session-manager__list" aria-busy={busy}>
      {busy && !groups.length && <div className="cb-cli-progress" role="status">
        <LoaderCircle size={14} className="spin" />{t('common.loading')}</div>}
      {!busy && !groups.length && !readError && !syncError && (
        <div className="codex-session-manager__empty">
          {t(query ? 'codebuddy.sessionManager.noMatching' : 'codebuddy.sessionManager.noSessions')}
        </div>
      )}
      {groups.map(group => {
        const visible = expanded.includes(group.cwd);
        const label = mask(resolveGroupLabel(group.cwd));
        return <div className="codex-session-folder" key={group.cwd}>
          <div className="codex-session-folder__row">
            <div className="codex-session-folder__left">
              <button type="button" className="codex-session-folder__expand" aria-expanded={visible}
                aria-label={t(visible ? 'common.collapse' : 'common.expand') + ' · ' + label} onClick={() => toggle(group.cwd)}>
                {visible ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
              </button>
              <Folder size={14} className="codex-session-folder__icon" />
              <button type="button" className="codex-session-folder__label" title={mask(group.cwd)} aria-expanded={visible}
                onClick={() => toggle(group.cwd)} ref={node => {
                  if (node) headings.current.set(group.cwd, node); else headings.current.delete(group.cwd);
                }}>{label}</button>
              <span className="codex-session-group__count">{group.sessions.length}</span>
            </div>
            <span className="codex-session-folder__time" title={date.format(group.latestUpdatedAt)}>
              {relativeTime(group.latestUpdatedAt)}
            </span>
          </div>
          {visible && <div className="codex-session-folder__children">
            {group.sessions.map(session => {
              const title = mask(session.title) || t('codebuddy.sessionManager.untitled');
              const id = session.sessionId;
              const copyLabel = t(copied === id ? 'common.copied' : 'codex.sessionManager.actions.copySessionId');
              return <div key={id} className="codex-session-row">
                <div className="codex-session-row__left">
                  <div className="codex-session-row__content">
                    <span className="codex-session-row__title" title={title}>{title}</span>
                    <span className="codex-session-row__meta" title={mask(id)}>{formatConversationId(mask(id))}</span>
                    <span className="codex-session-row__meta codex-session-row__cwd" title={mask(group.cwd)}>{mask(group.cwd)}</span>
                    {failed === id && <span role="alert" className="codebuddy-session-copy-error">{t('common.shared.export.copyFailed')}</span>}
                  </div>
                </div>
                <div className="codex-session-row__right">
                  <span className="codex-session-row__time" title={date.format(session.updatedAt)}>{relativeTime(session.updatedAt)}</span>
                  <button type="button" className="codex-session-row__copy-button" title={copyLabel} aria-label={copyLabel}
                    onClick={() => void copy(id)}>{copied === id ? <Check size={14} /> : <Copy size={14} />}</button>
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => setLaunch(session)}>
                    <Terminal size={14} />{t(unavailable ? 'codebuddyCliLogin.chooseAndContinue' : 'codebuddyCliLogin.continue')}
                  </button>
                </div>
              </div>;
            })}
          </div>}
        </div>;
      })}
    </div>
    {(page > 0 || records?.hasMore) && <div className="cb-cli-controls">
      <button type="button" className="btn btn-secondary" disabled={reading || !page} onClick={() => setPage(page - 1)}>{t('pagination.prev')}</button>
      <button type="button" className="btn btn-secondary" disabled={reading || !records?.hasMore} onClick={() => setPage(page + 1)}>{t('pagination.next')}</button>
    </div>}
    {launch && <CodebuddyCliLauncher account={account} session={{ ...launch, title: mask(launch.title), workingDir: mask(launch.workingDir) }}
      recovery={unavailable} mask={mask} onClose={launched => {
        setLaunch(undefined);
        if (launched) {
          if (unavailable) switchScope(false);
          setReload(n => n + 1);
        }
      }} />}
  </div>;
}
