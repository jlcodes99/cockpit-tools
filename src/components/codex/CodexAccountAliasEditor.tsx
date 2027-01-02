import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexAccount } from '../../types/codex';
import { getCodexAccountAlias, saveCodexAccountAlias } from '../../utils/codexAccountAlias';
import { SingleSelectDropdown } from '../SingleSelectDropdown';

type Props = {
  accounts: CodexAccount[];
  onClose: () => void;
  mask: (text: string) => string;
  renderBadge: (account: CodexAccount) => ReactNode;
};

export function CodexAccountAliasEditor({ accounts, mask, renderBadge, onClose }: Props) {
  const { t } = useTranslation();
  const [accountId, setAccountId] = useState(accounts[0]?.id ?? '');
  const [value, setValue] = useState(() => accounts[0] ? getCodexAccountAlias(accounts[0]) : '');
  const [error, setError] = useState(false);
  const [saving, setSaving] = useState(false);
  const selected = accounts.find(account => account.id === accountId);

  const select = (account?: CodexAccount) => {
    setAccountId(account?.id ?? '');
    setValue(account ? getCodexAccountAlias(account) : '');
    setError(false);
  };

  if (!selected) return null;

  return (
    <form className="codex-alias-editor" aria-label={t('codex.accountAlias.edit')} onSubmit={async event => {
      event.preventDefault();
      if (saving) return;
      setSaving(true);
      setError(false);
      try {
        await saveCodexAccountAlias(selected.id, value);
        onClose();
      } catch {
        setError(true);
      } finally {
        setSaving(false);
      }
    }}>
      <SingleSelectDropdown
        value={selected.id} disabled={saving}
        ariaLabel={t('common.shared.columns.account')}
        variant="compact"
        className="codex-alias-select"
        options={accounts.map(account => ({
          value: account.id,
          label: mask(getCodexAccountAlias(account) || account.email || t('common.apiKeyAccount')),
          badge: renderBadge(account),
        }))}
        onChange={id => select(accounts.find(account => account.id === id))}
      />
      <input className="form-input codex-alias-input" aria-label={t('codex.accountAlias.name')}
        placeholder={t('codex.accountAlias.placeholder')} maxLength={48} disabled={saving} value={value}
        onChange={event => { setValue(event.target.value); setError(false); }} />
      <div className="codex-alias-actions">
        <button className="btn btn-primary" type="submit" disabled={saving}>{t('common.save')}</button>
        <button className="btn btn-secondary" type="button" onClick={onClose}>{t('common.cancel')}</button>
      </div>
      {error && <span className="codex-alias-error" role="alert">{t('codex.accountAlias.error')}</span>}
    </form>
  );
}
