import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, RefreshCw, Search, X } from 'lucide-react';
import type { CodexAccount } from '../../types/codex';
import { buildCodexAccountPresentation } from '../../presentation/platformAccountPresentation';
import { platformPlanBadgeClasses } from '../../presentation/platformPlanBadge';
import { loadWakeupSessions, type WakeupSessionPage } from '../../services/codexWakeupService';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import './WakeupSessionPicker.css';

export function WakeupSessionPicker({ accounts, owner, selected, mask, onChange }: {
  accounts: Map<string, CodexAccount>;
  owner?: string;
  selected: string[];
  mask: (value: string) => string;
  onChange: (accountId: string, ids: string[]) => void;
}) {
  const { t } = useTranslation();
  const [page, setPage] = useState<WakeupSessionPage | null>(null);
  const [query, setQuery] = useState('');
  const [search, setSearch] = useState('');
  const [cursor, setCursor] = useState<string>();
  const [reload, setReload] = useState(0);
  const [busy, setBusy] = useState(true);
  const error = useModalErrorState();

  useEffect(() => {
    let disposed = false;
    setBusy(true);
    if (!cursor) setPage(null);
    error.clear();
    void loadWakeupSessions(search, cursor).then(result => {
      if (disposed) return;
      setPage(previous => {
        if (!cursor || previous?.accountId !== result.accountId) return result;
        const threads = new Map(previous.threads.map(row => [row.id, row]));
        for (const row of result.threads) threads.set(row.id, row);
        return { ...result, threads: [...threads.values()] };
      });
    }).catch(cause => {
      if (!disposed) error.report(t(/^(codex\.desktopResume\.|sessionWakeup\.)/.test(String(cause))
        ? String(cause) : 'codex.desktopResume.unavailable'));
    }).finally(() => { if (!disposed) setBusy(false); });
    return () => { disposed = true; };
  }, [cursor, search, reload, error.clear, error.report, t]);

  const refresh = () => { setCursor(undefined); setSearch(query); setReload(n => n + 1); };
  const currentId = owner || page?.accountId;
  const account = currentId ? accounts.get(currentId) : null;
  const presentation = account ? buildCodexAccountPresentation(account, t) : null;
  const wrong = Boolean(page && (page.accountId !== currentId || !account));
  const selectedSet = new Set(selected);
  const titles = new Map(page?.threads.map(thread => [thread.id, thread.title]));
  const label = (id: string) => titles.has(id) ? mask(titles.get(id)!) : id;
  const remove = (id: string) => onChange(owner ?? '', selected.filter(value => value !== id));

  return <div className="codex-wakeup-sessions">
    <p className="wakeup-hint">{t('sessionWakeup.help')}</p>
    {presentation && <div className="codex-wakeup-session-owner">
      <strong title={mask(presentation.displayName)}>{mask(presentation.displayName)}</strong>
      <span className={platformPlanBadgeClasses('codex', presentation.planClass || 'unknown')}>{presentation.planLabel}</span>
    </div>}
    {selected.length > 0 && <div className="codex-wakeup-session-chosen">
      {selected.map(id => <button type="button" className="btn btn-secondary" key={id}
        title={label(id) + ' · ' + id} onClick={() => remove(id)}>
        <span>{label(id)}</span><X size={13} />
      </button>)}
      <button type="button" className="btn btn-secondary" onClick={() => onChange('', [])}>
        {t('codex.sessionManager.actions.clearSelectedSessions')}
      </button>
    </div>}
    <div className="codex-wakeup-session-search">
      <input type="text" className="wakeup-input" value={query}
        placeholder={t('codex.sessionManager.search.titlePlaceholder')} aria-label={t('codex.sessionManager.search.titlePlaceholder')}
        onChange={event => setQuery(event.target.value)} onKeyDown={event => {
          if (event.key === 'Enter') { event.preventDefault(); if (!busy) refresh(); }
        }} />
      <button type="button" className="btn btn-secondary" disabled={busy} onClick={refresh}
        title={t(query ? 'codex.sessionManager.search.apply' : 'common.refresh')}
        aria-label={t(query ? 'codex.sessionManager.search.apply' : 'common.refresh')}>
        {query ? <Search size={15} /> : <RefreshCw size={15} />}
      </button>
    </div>
    <ModalErrorMessage message={error.message || (wrong ? t('sessionWakeup.wrongAccount') : '')} scrollKey={error.scrollKey} />
    {page && !wrong && <>
      {page.apiKey && <p className="wakeup-hint">{t('sessionWakeup.api')}</p>}
      <div className="codex-wakeup-session-list">
        {page.threads.map(thread => {
          const checked = selectedSet.has(thread.id);
          return <button type="button" key={thread.id} className="btn btn-secondary" aria-pressed={checked}
            title={label(thread.id) + ' · ' + thread.id}
            onClick={() => checked ? remove(thread.id) : onChange(page.accountId, [...selected, thread.id])}>
            <Check size={14} /><span>{label(thread.id)}</span><small>{thread.id.slice(-8)}</small>
          </button>;
        })}
      </div>
      {!busy && !page.threads.length && <p className="wakeup-hint">{t('codex.sessionManager.empty.searchTitle')}</p>}
      {!busy && page.nextCursor && <button type="button" className="btn btn-secondary"
        onClick={() => setCursor(page.nextCursor!)}>{t('pelican.loadMore')}</button>}
    </>}
    {busy && <span role="status">{t('common.loading')}</span>}
  </div>;
}
