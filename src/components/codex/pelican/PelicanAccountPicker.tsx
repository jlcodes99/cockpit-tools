import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexAccount } from '../../../types/codex';
import { PelicanAccountSummary } from './PelicanAccountSummary';
import { pelicanAccountRows, filterPelicanAccounts, togglePelicanVisible } from './pelicanSetupModel';
import { SingleSelectDropdown } from '../../SingleSelectDropdown';
import { getCodexAccountGroups, type CodexAccountGroup } from '../../../services/codexAccountGroupService';

interface Props {
  accounts: CodexAccount[];
  selected: ReadonlySet<string>;
  onChange: (next: Set<string>) => void;
  mask: (value: string) => string;
  busy: boolean;
  invalid?: boolean;
  actions?: ReactNode;
  status?: (id: string) => ReactNode;
}

/** The same account list is used for a one-off test and for editing schedules.
 * Selection belongs to the caller. Search only changes which rows Select all affects. */
export function PelicanAccountPicker({ accounts, selected, onChange, mask, busy, invalid, actions, status }: Props) {
  const { t } = useTranslation();
  const [search, setSearch] = useState('');
  const [groups, setGroups] = useState<CodexAccountGroup[]>([]);
  const [groupId, setGroup] = useState('');
  const [tag, setTag] = useState('');
  const [loadFailed, setLoadFailed] = useState(false);
  const [revision, reload] = useState(0);
  useEffect(() => {
    let disposed = false;
    void getCodexAccountGroups(true).then(data => {
      if (!disposed) { setGroups(data); setLoadFailed(false); }
    }).catch(() => { if (!disposed) setLoadFailed(true); });
    return () => { disposed = true; };
  }, [revision]);
  const choices = useMemo(() => pelicanAccountRows(accounts, groups, mask), [accounts, groups, mask]);
  const tags = useMemo(() => [...new Set(choices.flatMap(row => row.tags))], [choices]);
  const filtered = filterPelicanAccounts(choices, search, groupId, tag);
  const pausedCount = choices.filter(row => row.disabledRefresh && selected.has(row.account.id)).length;
  const current = new Set(accounts.filter(a => selected.has(a.id)).map(a => a.id));
  const hidden = search.trim() || groupId || tag ? current.size - filtered.filter(({ account }) => current.has(account.id)).length : 0;
  const allChecked = filtered.length > 0 && filtered.every(({ account }) => current.has(account.id));
  const toggle = (ids: string[]) => {
    if (!busy) onChange(togglePelicanVisible(current, ids));
  };
  return <>
    <div className="pelican-section-heading">
      <strong>{t('pelican.accounts')} ({current.size}/{accounts.length})</strong>
      <div className="pelican-actions">
        {actions}
        <button type="button" className="btn btn-secondary" disabled={busy || !filtered.length}
          onClick={() => toggle(filtered.map(({ account }) => account.id))}>
          {t(allChecked ? 'messages.clearSelection' : 'common.selectAll')}
        </button>
      </div>
    </div>
    {loadFailed && <p role="alert">{t('common.failed')} <button type="button" className="btn btn-secondary"
      onClick={() => reload(i => i + 1)}>{t('common.retry')}</button></p>}
    <div className="pelican-account-filters">
      <SingleSelectDropdown variant="compact" value={groupId} onChange={setGroup}
        ariaLabel={t('accounts.groups.allGroups')} options={[
          { value: '', label: t('accounts.groups.allGroups') },
          { value: '__ungrouped__', label: t('accounts.groups.ungrouped') },
          ...groups.map(group => ({ value: group.id, label: mask(group.name) })),
        ]} />
      <SingleSelectDropdown variant="compact" value={tag} onChange={setTag}
        ariaLabel={t('pelican.allTags')} options={[{ value: '', label: t('pelican.allTags') },
          ...tags.map(value => ({ value, label: mask(value) }))]} />
    <input
      type="search"
      value={search}
      placeholder={t('pelican.search')}
      aria-label={t('pelican.search')}
      onChange={(event) => setSearch(event.target.value)}
    />
    </div>
    <div className="pelican-account-list" data-field="accounts" tabIndex={-1} aria-invalid={invalid}>
      {!filtered.length && <p className="pelican-muted">{t(accounts.length ? 'workspaceUi.noMatches' : 'pelican.emptyAccounts')}</p>}
      {filtered.map(({ account, name, context, details, disabledRefresh }) => (
        <label className="pelican-account-choice" key={account.id}>
          <input type="checkbox" checked={current.has(account.id)} disabled={busy}
            onChange={() => toggle([account.id])} />
          <span className="pelican-account-identity">
            <span className="pelican-account-name" title={name}>{name}</span>
            {status?.(account.id)}
            {context.length > 0 && <small className="pelican-account-context" title={context.join(' · ')}>{context.join(' · ')}</small>}
            {details.length > 0 && <small className="pelican-account-tags" title={details.join(' · ')}>{details.join(' · ')}</small>}
          </span>
          {disabledRefresh && <small className="pelican-refresh-off">{t('accounts.groups.quotaRefreshOffBadge')}</small>}
          <PelicanAccountSummary account={account} />
        </label>
      ))}
    </div>
    {hidden > 0 && <div className="pelican-section-heading pelican-selection-note" role="status">
      <span>{t('pelicanMonitor.hiddenSelected', { count: hidden })}</span>
      <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => { setSearch(''); setGroup(''); setTag(''); }}>
        {t('accounts.clearFilter')}
      </button>
    </div>}
    {pausedCount > 0 && <p className="pelican-muted" role="status">{t('pelican.manualPaused', { total: pausedCount })}</p>}
    {invalid && <span className="pelican-field-error" role="alert">{t('pelican.selectAccounts')}</span>}
    <p className="pelican-muted">{t('pelican.accountHelp')}</p>
  </>;
}
