import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { getCodexAccountAlias, saveCodexAccountAlias } from '../../utils/codexAccountAlias';

type AliasAccount = { id: string; email: string; tags?: string[] | null };
type Props = { accounts: AliasAccount[]; mask: (text: string) => string; onSaved?: () => void };

export function CodexAccountAliasEditor({ accounts, mask, onSaved }: Props) {
  const { i18n } = useTranslation();
  const zh = i18n.language.toLowerCase().startsWith('zh');
  const [open, setOpen] = useState(false);
  const [accountId, setAccountId] = useState('');
  const [value, setValue] = useState('');
  const [error, setError] = useState(false);
  const selected = accounts.find((account) => account.id === accountId);
  const select = (account: AliasAccount | undefined) => {
    setAccountId(account?.id ?? '');
    setValue(account ? getCodexAccountAlias(account) : '');
    setError(false);
  };
  if (!accounts.length) return null;
  return <>
    <button type="button" className="btn btn-secondary" onClick={() => {
      select(accounts[0]);
      setOpen(!open);
    }}>{zh ? '编辑账号显示名' : 'Edit account display names'}</button>
    {open && <form className="account-selection-toolbar" aria-label={zh ? '账号显示名' : 'Account display name'} onSubmit={(event) => {
      event.preventDefault();
      if (!selected) return;
      try {
        saveCodexAccountAlias(selected.id, value);
        onSaved?.();
        setOpen(false);
      } catch {
        setError(true);
      }
    }}>
      <select aria-label={zh ? '账号' : 'Account'} value={accountId} onChange={(e) => select(accounts.find((account) => account.id === e.target.value))}>
        {accounts.map((account) => <option key={account.id} value={account.id}>{mask(account.email)}</option>)}
      </select>
      <input aria-label={zh ? '显示名' : 'Display name'} placeholder={zh ? '留空则显示邮箱' : 'Leave blank to show email'} maxLength={48}
        value={value} onChange={(e) => setValue(e.target.value)} />
      <button className="btn btn-primary" type="submit" disabled={!selected}>{zh ? '保存' : 'Save'}</button>
      <button className="btn btn-secondary" type="button" onClick={() => setOpen(false)}>{zh ? '取消' : 'Cancel'}</button>
      {error && <span role="alert">{zh ? '无法保存显示名' : 'Could not save display name'}</span>}
    </form>}
  </>;
}
