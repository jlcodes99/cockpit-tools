import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { open } from '@tauri-apps/plugin-dialog';
import { Copy, FolderOpen, LoaderCircle, Pencil, Play, Plus, RefreshCw, Search, Terminal, Trash2 } from 'lucide-react';
import { DialogFrame } from '../DialogFrame';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { AccountOverviewToolbar } from '../AccountOverviewToolbar';
import { CodebuddyCliLauncher } from './CodebuddyCliLauncher';
import { CliAccountPicker, CliConfirm, CliIdentity, type CliMask } from './CodebuddyCliManagement';
import type { CodebuddyCliLogin } from '../../stores/useCodebuddyCliLoginStore';
import { listCliInstances, removeCliInstance, saveCliInstance, type CodebuddyCliInstance } from '../../services/codebuddyCliService';

type Props = {
  accounts: CodebuddyCliLogin[];
  mask: CliMask;
  onOpenT3: (id: string) => void;
  onAccounts: () => void;
};
type Editor = { action: 'new' } | { action: 'edit' | 'duplicate'; row: CodebuddyCliInstance };

function InstanceEditor({ editor, accounts, onSave, mask, onClose }: Pick<Props, 'accounts' | 'mask'> & {
  editor: Editor; onSave: (rows: CodebuddyCliInstance[]) => void; onClose: () => void;
}) {
  const { t } = useTranslation();
  const form = useId();
  const source = editor.action === 'new' ? undefined : editor.row;
  const [name, setName] = useState(() => editor.action === 'duplicate'
    ? t('instances.form.copyName', { name: editor.row.name }) : source?.name ?? '');
  const [accountId, setAccountId] = useState(source?.account.cliLoginId ?? accounts[0]?.id ?? '');
  const [directory, setDirectory] = useState(source?.workingDir ?? '');
  const [failure, setFailure] = useState('');
  const [busy, setBusy] = useState(false);
  const nameField = useRef<HTMLInputElement>(null);
  const directoryField = useRef<HTMLInputElement>(null);
  const accountField = useRef<HTMLDivElement>(null);
  const title = t(editor.action === 'edit' ? 'codebuddyCli.editInstance'
    : editor.action === 'duplicate' ? 'instances.actions.duplicate' : 'codebuddyCli.newInstance');
  const nameError = failure === 'nameRequired';
  const pathError = failure === 'workingDirInvalid';
  const accountError = failure === 'accountMissing';

  function fail(code: string) {
    setFailure(code);
    const field = code === 'nameRequired' ? nameField.current
      : code === 'workingDirInvalid' ? directoryField.current
      : code === 'accountMissing' ? accountField.current?.querySelector('button') : null;
    requestAnimationFrame(() => field?.focus());
  }
  const choose = async () => {
    setFailure('');
    try {
      const value = await open({ directory: true, multiple: false, defaultPath: directory || undefined });
      if (value) setDirectory(value);
    } catch (cause) {
      setFailure(t('messages.actionFailed', { action: t('codebuddyCli.chooseDirectory'), error: String(cause) }));
    }
  };
  const submit = async () => {
    if (busy) return;
    if (!name.trim()) return fail('nameRequired');
    if (!accounts.some(row => row.id === accountId)) return fail('accountMissing');
    if (!directory.trim()) return fail('workingDirInvalid');
    setFailure('');
    setBusy(true);
    try {
      const rows = await saveCliInstance({
        id: editor.action === 'edit' ? editor.row.id : undefined, name: name.trim(),
        account: { cliLoginId: accountId }, workingDir: directory.trim(),
      });
      onSave(rows);
      onClose();
    } catch (error) {
      const code = String(error);
      if (code === 'CODEBUDDY_CLI_TIMEOUT') return fail(t('common.configSaveTimeout'));
      fail(['nameRequired', 'accountMissing', 'workingDirInvalid'].includes(code) ? code
        : t('codebuddyCli.errors.' + code, { defaultValue: t('codebuddyCli.errors.storageError') }));
    } finally { setBusy(false); }
  };
  return createPortal(<div className="modal-overlay">
    <DialogFrame className="modal cb-cli-editor" title={title} onClose={onClose}>
      <form className="modal-body cli-launch-fields" id={form} onSubmit={event => { event.preventDefault(); void submit(); }}>
        <ModalErrorMessage message={nameError || pathError || accountError ? null : failure} />
        <div className="cli-launch-field">
          <label htmlFor={form + '-name'}>{t('instances.form.name')}</label>
          <input type="text" ref={nameField} id={form + '-name'} className="cli-launch-input" value={name} title={name}
            aria-invalid={nameError} placeholder={t('instances.form.namePlaceholder')} disabled={busy}
            onChange={event => { setName(event.target.value); setFailure(''); }} />
          {nameError && <span className="cb-cli-invalid" role="alert">{t('codebuddyCli.errors.nameRequired')}</span>}
        </div>
        <div className="cli-launch-field" ref={accountField}>
          <span>{t('instances.form.bindAccount')}</span>
          <CliAccountPicker accounts={accounts} selected={accountId} mask={mask} disabled={busy}
            onChange={value => { setAccountId(value); setFailure(''); }} />
          {accountError && <span className="cb-cli-invalid" role="alert">{t('codebuddyCli.selectAccount')}</span>}
        </div>
        <div className="cli-launch-field">
          <label htmlFor={form + '-dir'}>{t('instances.form.workingDir')}</label>
          <div className="cli-launch-directory-control">
            <input type="text" ref={directoryField} id={form + '-dir'} className="cli-launch-input" value={directory}
              aria-invalid={pathError} title={directory} disabled={busy} placeholder={t('codebuddyCli.chooseDirectory')}
              onChange={event => { setDirectory(event.target.value); setFailure(''); }} />
            <button type="button" className="btn btn-secondary icon-only cli-launch-folder" disabled={busy}
              title={t('codebuddyCli.chooseDirectory')} aria-label={t('codebuddyCli.chooseDirectory')}
              onClick={() => void choose()}><FolderOpen size={15} /></button>
          </div>
          {pathError && <span className="cb-cli-invalid" role="alert">{t('codebuddyCli.errors.workingDirInvalid')}</span>}
        </div>
        <p className="cb-cli-muted">{t('codebuddyCliLogin.instancesHelp')}</p>
      </form>
      <div className="modal-footer">
        <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.cancel')}</button>
        <button type="submit" className="btn btn-primary" form={form} disabled={busy}>
          {busy && <LoaderCircle size={14} className="spin" />}{t('common.save')}
        </button>
      </div>
    </DialogFrame>
  </div>, document.body);
}

export function CodebuddyCliInstances({ accounts, mask, onAccounts, onOpenT3 }: Props) {
  const { t } = useTranslation();
  const [rows, setRows] = useState<CodebuddyCliInstance[]>([]);
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState(true);
  const [failure, setFailure] = useState('');
  const [editor, setEditor] = useState<Editor>();
  const [remove, setRemove] = useState<CodebuddyCliInstance>();
  const [launch, setLaunch] = useState<CodebuddyCliInstance>();
  const sequence = useRef(0);
  const apply = (items: CodebuddyCliInstance[]) => {
    ++sequence.current;
    setRows(items);
    setBusy(false);
    setFailure('');
  };
  const refresh = useCallback(async () => {
    const id = ++sequence.current;
    setBusy(true);
    setFailure('');
    try {
      const result = await listCliInstances();
      if (id === sequence.current) setRows(result);
    } catch (cause) {
      if (id === sequence.current) setFailure(t(cause === 'CODEBUDDY_CLI_TIMEOUT' ? 'instances.readTimeout' : 'codebuddyCli.errors.storageError'));
    } finally {
      if (id === sequence.current) setBusy(false);
    }
  }, [t]);
  useEffect(() => { void refresh(); return () => { sequence.current++; }; }, [refresh]);
  const byId = new Map(accounts.map(account => [account.id, account]));
  const target = launch && byId.get(launch.account.cliLoginId);
  const needle = query.trim().toLocaleLowerCase();
  const visible = rows.filter(row => [row.name, row.workingDir, byId.get(row.account.cliLoginId)?.name]
    .some(value => value?.toLocaleLowerCase().includes(needle)));
  const current = remove && byId.get(remove.account.cliLoginId);
  return <div className="cb-cli-instances">
    <AccountOverviewToolbar className="instances-toolbar">
      <div className="toolbar-left">
        <div className="search-box">
          <Search size={16} className="search-icon" />
          <input type="text" placeholder={t('instances.search')} aria-label={t('instances.search')}
            value={query} onChange={event => setQuery(event.target.value)} />
        </div>
      </div>
      <div className="toolbar-right">
        <button type="button" className="btn btn-secondary icon-only" onClick={() => void refresh()}
          title={t('common.refresh')} aria-label={t('common.refresh')} disabled={busy}>
          <RefreshCw size={15} className={busy ? 'spin' : ''} />
        </button>
        <button type="button" className="btn btn-primary" onClick={() => accounts.length ? setEditor({ action: 'new' }) : onAccounts()}>
          <Plus size={15} />{t(accounts.length ? 'instances.actions.create' : 'common.shared.addAccount')}
        </button>
      </div>
    </AccountOverviewToolbar>
    <ModalErrorMessage message={failure} />
    {!rows.length && !failure && (busy ? <div role="status" className="cb-cli-progress">{t('common.loading')}</div>
      : <div className="empty-state"><Terminal size={40} /><h3>{t('codebuddyCli.noInstances')}</h3>
          <p>{t('codebuddyCliLogin.instancesHelp')}</p></div>)}
    {rows.length > 0 && !visible.length && <div className="empty-state">{t('instances.noMatches')}</div>}
    <div className="cb-cli-instance-list">
      {visible.map(row => {
        const account = byId.get(row.account.cliLoginId);
        const name = mask(row.name);
        const path = mask(row.workingDir);
        return <div className="cb-cli-instance" key={row.id}>
          <div className="cb-cli-project">
            <strong title={name}>{name}</strong>
            <span title={path} dir="auto">{path}</span>
          </div>
          {account ? <CliIdentity account={account} mask={mask} /> :
            <button type="button" className="btn btn-secondary btn-sm" onClick={onAccounts}>
              {t('codebuddyCli.errors.accountMissing')}
            </button>}
          <div className="cb-cli-controls">
            <button type="button" className="btn btn-secondary icon-only" aria-label={t('instances.actions.edit')}
              title={t('instances.actions.edit')} onClick={() => setEditor({ action: 'edit', row })}><Pencil size={14} /></button>
            <button type="button" className="btn btn-secondary icon-only" aria-label={t('instances.actions.duplicate')}
              title={t('instances.actions.duplicate')} onClick={() => setEditor({ action: 'duplicate', row })}><Copy size={14} /></button>
            <button type="button" className="btn btn-secondary icon-only" aria-label={t('common.delete')}
              title={t('common.delete')} onClick={() => setRemove(row)}><Trash2 size={14} /></button>
            <button type="button" className="btn btn-primary" disabled={!account} onClick={() => setLaunch(row)}>
              <Play size={14} />{t('instances.actions.start')}
            </button>
          </div>
        </div>;
      })}
    </div>
    {editor && <InstanceEditor editor={editor} onSave={apply} accounts={accounts} mask={mask} onClose={() => setEditor(undefined)} />}
    {remove && <CliConfirm title={t('common.confirmDelete')} confirm={t('common.delete')}
      onClose={() => setRemove(undefined)} onSubmit={async () => {
        try { apply(await removeCliInstance(remove.id)); }
        catch { throw new Error(t('codebuddyCli.errors.storageError')); }
      }}>
      <strong className="cb-cli-preview" title={mask(remove.name)}>{mask(remove.name)}</strong>
      <span className="cb-cli-preview cb-cli-muted" title={mask(remove.workingDir)}>{mask(remove.workingDir)}</span>
      {current && <CliIdentity account={current} mask={mask} />}
      <p className="cb-cli-muted">{t('codebuddyCli.removeConfirmation')}</p>
    </CliConfirm>}
    {target && launch && <CodebuddyCliLauncher account={target} instance={launch} mask={mask}
      onOpenT3={onOpenT3} onClose={() => { setLaunch(undefined); void refresh(); }} />}
  </div>;
}
