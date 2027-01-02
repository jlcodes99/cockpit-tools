import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { CheckCircle2, ChevronDown, Download, Loader2, RefreshCw, RotateCcw, Search, ShieldAlert, Trash2, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { ModalErrorMessage, useModalErrorState } from './ModalErrorMessage';
import { useModalScrollLock } from '../hooks/useModalScrollLock';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import * as service from '../services/accountRecycleBinService';
import { getSnapshotPlanBadge } from '../presentation/platformPlanBadge';
import './AccountRecycleBinModal.css';

interface Props {
  platform?: service.RecycleBinPlatform;
  onClose: () => void;
  onRestored: () => Promise<void>;
  maskAccountText: (value: string) => string;
}
type Confirmation = { kind: 'delete'; account: service.RecycledAccount } | { kind: 'empty'; ids: string[] };

export function AccountRecycleBinButton({ onOpen }: { onOpen: () => void }) {
  const { t } = useTranslation();
  const title = t('common.recycleBin.title');
  return (
    <button type="button" className="btn btn-secondary account-overview-recycle" title={title} aria-label={title}
      onClick={(event) => {
        // WebKit doesn't focus buttons on pointer clicks. Give the dialog its return target.
        event.currentTarget.focus();
        onOpen();
      }}>
      <Trash2 size={14} /><span>{title}</span>
    </button>
  );
}

export function AccountRecycleBinModal({ platform = 'codex', onClose, onRestored, maskAccountText }: Props) {
  const { t } = useTranslation();
  const [accounts, setAccounts] = useState<service.RecycledAccount[]>([]);
  const [search, setSearch] = useState('');
  const [selectedPlan, setSelectedPlan] = useState('');
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [exported, setExported] = useState(false);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const error = useModalErrorState();
  const mounted = useRef(true);
  const busyRef = useRef(false);
  const sequence = useRef(0);
  const dialogRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const cancelConfirmation = () => {
    dialogRef.current?.focus();
    setConfirmation(null);
    error.clear();
  };
  useModalScrollLock(true);
  useEscCloseTopmost(true, () => {
    if (confirmation && !busy) cancelConfirmation();
    else onClose();
  }, dialogRef);
  useModalFocusTrap(dialogRef, true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; sequence.current += 1; };
  }, []);
  const reload = useCallback(async () => {
    const request = ++sequence.current;
    setLoading(true);
    error.clear();
    try {
      const result = await service.listRecycledAccounts(platform);
      if (mounted.current && sequence.current === request) setAccounts(result);
    } catch (cause) {
      if (mounted.current && sequence.current === request) error.report(
        String(cause).includes('RECYCLE_BIN_READ_TIMEOUT')
          ? t('common.recycleBin.loadTimeout')
          : t('common.recycleBin.operationFailed', { error: String(cause) }),
      );
    } finally {
      if (mounted.current && sequence.current === request) setLoading(false);
    }
  }, [error.clear, error.report, platform, t]);
  useEffect(() => { void reload(); }, [reload]);

  const execute = async (action: () => Promise<void | boolean>, removedIds: string[], restored = false) => {
    if (busyRef.current) return;
    busyRef.current = true;
    // Move focus before the pending operation disables its button.
    dialogRef.current?.focus();
    setBusy(true);
    setExported(false);
    error.clear();
    try {
      if (await action() === false) return;
      if (mounted.current && removedIds.length > 0) {
        // The mutation has committed. Never offer the completed action again if a read fails.
        const removed = new Set(removedIds);
        setAccounts(previous => previous.filter(account => !removed.has(account.id)));
        setConfirmation(null);
        await reload();
      }
      if (restored) {
        try { await onRestored(); }
        catch {
          if (mounted.current) error.report(t('common.recycleBin.refreshFailed'));
        }
      }
    } catch (cause) {
      if (mounted.current) error.report(t('common.recycleBin.operationFailed', { error: String(cause) }));
    } finally {
      busyRef.current = false;
      if (mounted.current) setBusy(false);
    }
  };
  const save = async (ids: string[]) => {
    const saved = await service.saveRecycledAccounts(platform, ids);
    if (saved && mounted.current) setExported(true);
    return saved;
  };
  const requestConfirmation = (next: Confirmation) => {
    error.clear();
    setExported(false);
    setConfirmation(next);
  };
  const confirm = (exportFirst = false) => {
    if (!confirmation || platform === 'codebuddy_cli') return;
    const snapshot = confirmation;
    const ids = snapshot.kind === 'empty' ? snapshot.ids : [snapshot.account.id];
    void execute(async () => {
      if (exportFirst && !await save(ids)) return false;
      await service.deleteRecycledAccounts(platform, ids, snapshot.kind === 'empty');
    }, ids);
  };
  const canDelete = platform !== 'codebuddy_cli';
  const canExport = canDelete && platform !== 'gemini_desktop';
  const displayName = (account: service.RecycledAccount) => (
    platform !== 'codex' ? account.email
    : resolveCodexAccountDisplayName({ ...account, id: account.account_id }, t('common.apiKeyAccount'))
  );
  const name = (account: service.RecycledAccount) => maskAccountText(displayName(account));
  const accountPlans = useMemo(() => accounts.map((account) => {
    const tier = getSnapshotPlanBadge(platform, account.account_id, account.plan_type, t);
    const filterValue = 'plan:' + (tier.className === 'unknown' && tier.label === '—' ? '' : tier.label);
    return { account, tier, filterValue };
  }), [accounts, platform, t]);
  const planOptions = Array.from(new Set([
    ...accountPlans.map(({ filterValue }) => filterValue),
    ...(selectedPlan ? [selectedPlan] : []),
  ])).sort();
  const query = search.trim().toLowerCase();
  const visibleAccounts = accountPlans.filter(({ account, filterValue }) =>
    (!selectedPlan || selectedPlan === filterValue) &&
    (!query || [displayName(account), account.account_name, account.email, name(account)]
      .some((value) => value?.toLowerCase().includes(query))),
  );
  return createPortal(
    <div className="modal-overlay account-recycle-bin-overlay">
      <div ref={dialogRef} className="modal account-recycle-bin-modal" role="dialog" aria-modal="true"
        aria-labelledby="account-recycle-bin-title" aria-busy={busy || loading} tabIndex={-1}>
        <div className="modal-header">
          <div className="account-recycle-bin-heading"><span className="account-recycle-bin-icon"><Trash2 size={19} /></span><h2 id="account-recycle-bin-title">{t('common.recycleBin.title')}</h2></div>
          <button type="button" className="btn btn-secondary icon-only" onClick={onClose} aria-label={t('common.close')}><X size={18} /></button>
        </div>
        <div className="modal-body">
          <p className="account-recycle-bin-description">{t(platform === 'codebuddy_cli' ? 'codebuddyCliLogin.recycleHelp' : platform === 'antigravity' ? 'accounts.recycleBinDescription' : 'common.recycleBin.description')}</p>
          <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
          {exported && <p className="account-recycle-bin-notice" role="status"><CheckCircle2 size={15} />{t('common.recycleBin.exported')}</p>}
          {confirmation ? (
            <div className="account-recycle-bin-confirm" role="alert">
              <ShieldAlert size={24} />
              <h3>{t('common.recycleBin.confirmTitle')}</h3>
              <p>{confirmation.kind === 'empty'
                ? t('common.recycleBin.confirmEmpty', { count: confirmation.ids.length })
                : t('common.recycleBin.confirmDelete', { name: name(confirmation.account) })}</p>
              {canExport && <p className="account-recycle-bin-export-hint">{t('common.recycleBin.exportHint')}</p>}
            </div>
          ) : loading && accounts.length === 0 ? (
            <p className="account-recycle-bin-empty" role="status"><Loader2 size={18} className="spin" />{t('common.loading')}</p>
          ) : accounts.length === 0 ? !error.message && (
            <div className="account-recycle-bin-empty"><Trash2 size={30} strokeWidth={1.4} /><p>{t('common.recycleBin.empty')}</p></div>
          ) : (
            <>
              <div className="account-recycle-bin-filters">
                <div className="search-box">
                  <Search size={14} className="search-icon" aria-hidden="true" />
                  <input ref={searchRef} type="text" value={search} placeholder={t('common.shared.search')}
                    aria-label={t('common.shared.search')} onChange={(event) => setSearch(event.target.value)} />
                </div>
                <div className="account-recycle-bin-plan-filter">
                  <select value={selectedPlan} aria-label={t('common.shared.columns.plan')}
                    onChange={(event) => setSelectedPlan(event.target.value)}>
                    <option value="">{t('common.recycleBin.allPlans')}</option>
                    {planOptions.map((value) => (
                      <option key={value} value={value}>{value.slice('plan:'.length) || t('common.unknown')}</option>
                    ))}
                  </select>
                  <ChevronDown size={14} aria-hidden="true" />
                </div>
              </div>
              <div className="account-recycle-bin-toolbar">
                <span role="status">{query || selectedPlan
                  ? t('common.recycleBin.matchCount', { visible: visibleAccounts.length, total: accounts.length })
                  : t('common.recycleBin.count', { count: accounts.length })}</span>
                {canExport && (
                  <button type="button" className="btn btn-secondary" disabled={busy || loading} onClick={() => void execute(() => save(accounts.map((account) => account.id)), [])}><Download size={14} />{t('common.recycleBin.exportAll')}</button>
                )}
              </div>
              {visibleAccounts.length === 0 ? (
                <div className="account-recycle-bin-empty">
                  <p>{t('accounts.noMatch.title')}</p>
                  <button type="button" className="btn btn-secondary" onClick={() => {
                    searchRef.current?.focus();
                    setSearch('');
                    setSelectedPlan('');
                  }}>{t('accounts.clearFilter')}</button>
                </div>
              ) : (
                <ul className="account-recycle-bin-list">
                  {visibleAccounts.map(({ account, tier }) => (
                    <li key={account.id} className="account-recycle-bin-row">
                      <div className="account-recycle-bin-account">
                        <div className="account-recycle-bin-identity"><strong title={name(account)}>{name(account)}</strong>
                        <span className={`tier-badge ${tier.className}`} title={tier.title || tier.label}>{tier.label}</span>
                        </div>
                        <small>{t('common.recycleBin.deletedAt', { time: new Date(account.deleted_at * 1000).toLocaleString() })}</small>
                      </div>
                      <div className="account-recycle-bin-actions">
                        <button type="button" className="btn btn-secondary" disabled={busy || loading} onClick={() => void execute(() => service.restoreRecycledAccount(platform, account.id), [account.id], true)}><RotateCcw size={14} />{t('common.recycleBin.restore')}</button>
                        {canExport && (
                          <button type="button" className="btn btn-secondary" disabled={busy || loading} onClick={() => void execute(() => save([account.id]), [])}><Download size={14} />{t('common.recycleBin.export')}</button>
                        )}
                        {canDelete && <button type="button" className="btn btn-danger" disabled={busy || loading} onClick={() => requestConfirmation({ kind: 'delete', account })}><Trash2 size={14} />{t('common.recycleBin.deletePermanently')}</button>}
                      </div>
                    </li>
                  ))}
                </ul>
              )}
              {canExport && <p className="account-recycle-bin-export-hint">{t('common.recycleBin.exportHint')}</p>}
            </>
          )}
        </div>
        <div className="modal-footer">
          {busy && <span className="account-recycle-bin-progress" role="status"><Loader2 size={14} className="spin" />{t('common.processing')}</span>}
          {confirmation ? <>
            <button key="cancel-confirmation" type="button" className="btn btn-secondary" autoFocus disabled={busy}
              onClick={() => { setExported(false); cancelConfirmation(); }}>
              {t('common.cancel')}
            </button>
            <button type="button" className="btn btn-danger" disabled={busy} onClick={() => confirm()}>{t(confirmation.kind === 'empty' ? 'common.recycleBin.emptyBin' : 'common.recycleBin.deletePermanently')}</button>
            {canExport && (
              <button type="button" className="btn btn-primary" disabled={busy} onClick={() => confirm(true)}><Download size={14} />{t(confirmation.kind === 'empty' ? 'common.recycleBin.exportAndEmpty' : 'common.recycleBin.exportAndDelete')}</button>
            )}
          </> : <>
            <button type="button" className="btn btn-secondary" disabled={busy || loading} onClick={() => void reload()}><RefreshCw size={14} className={loading ? 'spin' : undefined} />{loading ? t('common.loading') : t('common.refresh')}</button>
            {canDelete && <button type="button" className="btn btn-danger" disabled={busy || loading || accounts.length === 0} onClick={() => requestConfirmation({ kind: 'empty', ids: accounts.map((account) => account.id) })}><Trash2 size={14} />{t('common.recycleBin.emptyBin')}</button>}
          </>}
          {!confirmation && <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.close')}</button>}
        </div>
      </div>
    </div>, document.body,
  );
}
