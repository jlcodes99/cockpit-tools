import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Pencil } from 'lucide-react';
import type { CodexAccount } from '../../types/codex';
import { getCodexAccountAlias, saveCodexAccountAlias } from '../../utils/codexAccountAlias';
import { SingleSelectDropdown } from '../SingleSelectDropdown';

type Props = {
  accounts: CodexAccount[];
  mask: (text: string) => string;
  renderBadge: (account: CodexAccount) => ReactNode;
};

export function CodexAccountAliasEditor({ accounts, mask, renderBadge }: Props) {
  const { t } = useTranslation();
  const [accountId, setAccountId] = useState('');
  const [value, setValue] = useState('');
  const [error, setError] = useState(false);
  const selected = accounts.find(account => account.id === accountId);

  const select = (account?: CodexAccount) => {
    setAccountId(account?.id ?? '');
    setValue(account ? getCodexAccountAlias(account) : '');
    setError(false);
  };

  if (!accounts.length) return null;
  if (!selected) {
    return (
      <button type="button" className="btn btn-secondary" onClick={() => select(accounts[0])}>
        <Pencil size={15} aria-hidden="true" />
        {t('codex.accountAlias.edit')}
      </button>
    );
  }

  return (
    <form className="codex-alias-editor" aria-label={t('codex.accountAlias.edit')} onSubmit={event => {
      event.preventDefault();
      setError(false);
      try {
        saveCodexAccountAlias(selected.id, value);
        select();
      } catch {
        setError(true);
      }
    }}>
      <SingleSelectDropdown
        value={selected.id}
        ariaLabel={t('common.shared.columns.account')}
        variant="compact"
        className="codex-alias-select"
        options={accounts.map(account => ({
          value: account.id,
          label: mask(account.email || getCodexAccountAlias(account) || t('common.apiKeyAccount')),
          badge: renderBadge(account),
        }))}
        onChange={id => select(accounts.find(account => account.id === id))}
      />
      <input className="form-input codex-alias-input" aria-label={t('codex.accountAlias.name')}
        placeholder={t('codex.accountAlias.placeholder')} maxLength={48} value={value}
        onChange={event => { setValue(event.target.value); setError(false); }} />
      <div className="codex-alias-actions">
        <button className="btn btn-primary" type="submit">{t('common.save')}</button>
        <button className="btn btn-secondary" type="button" onClick={() => select()}>{t('common.cancel')}</button>
      </div>
      {error && <span className="codex-alias-error" role="alert">{t('codex.accountAlias.error')}</span>}
    </form>
  );
}
