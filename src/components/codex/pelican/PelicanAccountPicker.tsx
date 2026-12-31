import { useMemo, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexAccount } from '../../../types/codex';
import { PelicanAccountSummary } from './PelicanAccountSummary';
import { pelicanAccountContext } from './pelicanSetupModel';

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
  const choices = useMemo(() => accounts.map(account => ({
    account, context: pelicanAccountContext(account, account.id, account.email),
  })), [accounts]);
  const query = search.trim().toLowerCase();
  const filtered = choices.filter(({ account, context }) =>
    [account.email, ...context, ...(account.tags ?? [])].join(' ').toLowerCase().includes(query),
  );
  const current = new Set(accounts.filter(a => selected.has(a.id)).map(a => a.id));
  const hidden = query ? current.size - filtered.filter(({ account }) => current.has(account.id)).length : 0;
  const allChecked = filtered.length > 0 && filtered.every(({ account }) => current.has(account.id));
  const toggle = (ids: string[], remove: boolean) => {
    if (busy) return;
    const next = new Set(current);
    ids.forEach(id => remove ? next.delete(id) : next.add(id));
    onChange(next);
  };
  return <>
    <div className="pelican-section-heading">
      <strong>{t('pelican.accounts')} ({current.size}/{accounts.length})</strong>
      <div className="pelican-actions">
        {actions}
        <button type="button" className="btn btn-secondary" disabled={busy || !filtered.length}
          onClick={() => toggle(filtered.map(({ account }) => account.id), allChecked)}>
          {t(allChecked ? 'messages.clearSelection' : 'common.selectAll')}
        </button>
      </div>
    </div>
    <input type="search" value={search} placeholder={t('pelican.search')} aria-label={t('pelican.search')}
      onChange={event => setSearch(event.target.value)} />
    <div className="pelican-account-list" data-field="accounts" tabIndex={-1} aria-invalid={invalid}>
      {!filtered.length && <p className="pelican-muted">{t(accounts.length ? 'workspaceUi.noMatches' : 'pelican.emptyAccounts')}</p>}
      {filtered.map(({ account, context }) => (
        <label className="pelican-account-choice" key={account.id}>
          <input type="checkbox" checked={current.has(account.id)} disabled={busy}
            onChange={() => toggle([account.id], current.has(account.id))} />
          <span className="pelican-account-identity">
            <span className="pelican-account-name">
              {mask(account.email || account.id)}
              {status?.(account.id)}
            </span>
            {context.length > 0 && <small className="pelican-account-context">{context.map(mask).join(' · ')}</small>}
            {account.tags?.length ? <small className="pelican-account-tags">{account.tags.join(' · ')}</small> : null}
          </span>
          <PelicanAccountSummary account={account} />
        </label>
      ))}
    </div>
    {hidden > 0 && <div className="pelican-section-heading pelican-selection-note" role="status">
      <span>{t('pelicanMonitor.hiddenSelected', { count: hidden })}</span>
      <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => setSearch('')}>
        {t('accounts.clearFilter')}
      </button>
    </div>}
    {invalid && <span className="pelican-field-error" role="alert">{t('pelican.selectAccounts')}</span>}
    <p className="pelican-muted">{t('pelican.accountHelp')}</p>
  </>;
}
