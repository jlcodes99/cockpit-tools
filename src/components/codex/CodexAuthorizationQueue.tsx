import { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { ChevronLeft, ChevronRight, KeyRound } from 'lucide-react';
import { DialogFrame } from '../DialogFrame';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { CodexAccountPlanBadge } from './CodexAccountPlanBadge';
import type { CodexAccount } from '../../types/codex';
import { emitAccountsChanged } from '../../utils/accountSyncEvents';
import { resolveCodexAccountDisplayName } from '../../utils/codexAccountDisplayName';
import { readDurableUiSetting, saveDurableUiSetting, subscribeDurableUiSetting } from '../../utils/durableUiSettings';
import { runQueuedLogin } from '../../services/codexQueuedLogin';
import {
  failedLogin, needsQueuedLogin, newLoginQueue, restoreLoginQueue, retryFailedLogins,
  SerialLogins, type Interruption, type LoginQueue, type LoginResult,
} from '../../utils/codexAuthorizationQueue';
import './CodexAuthorizationQueue.css';

const KEY = 'agtools.codex.authorization_queue.v1';
const PAGE = 20;
const messages: Record<LoginResult, string> = {
  pending: 'codex.pendingAuth.badge', completed: 'common.shared.oauth.success',
  skipped: 'common.shared.import.progress.statusSkipped', mismatch: 'common.shared.oauth.reauthorizationAccountMismatch',
  timeout: 'common.apiBudget.timeout', missing: 'instances.quota.accountMissing', failed: 'common.shared.oauth.failed',
  proxy: 'codex.oauthProxy.connectFailed', busy: 'codex.loginQueue.busy', closed: 'codex.tempLogin.closedWithoutLogin',
};

function readQueue() {
  return restoreLoginQueue(readDurableUiSetting(KEY));
}

export function CodexAuthorizationQueue({ accounts, selected, mask, refresh }: {
  accounts: CodexAccount[];
  selected: ReadonlySet<string>;
  mask: (value: string) => string;
  refresh: () => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [queue, setQueue] = useState(readQueue);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const [saveFailed, setSaveFailed] = useState(false);
  const [page, setPage] = useState(0);
  const runner = useRef<SerialLogins | null>(null);
  const mounted = useRef(true);
  const write = useRef(0);
  const accountsById = useMemo(() => new Map(accounts.map(a => [a.id, a])), [accounts]);
  const live = useRef(accountsById);
  live.current = accountsById;
  const chosen = useMemo(() => Array.from(selected).filter(id => {
    const account = accountsById.get(id);
    return account && needsQueuedLogin(account);
  }), [selected, accountsById]);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      runner.current?.interrupt('pause');
    };
  }, []);
  useEffect(() => {
    if (open || saveFailed) return;
    return subscribeDurableUiSetting(KEY, () => { if (!runner.current) setQueue(readQueue()); });
  }, [open, saveFailed]);

  const checkpoint = (value: LoginQueue) => {
    const version = ++write.current;
    const onSaved = (failed: boolean) => {
      if (mounted.current && version === write.current) setSaveFailed(failed);
    };
    void saveDurableUiSetting(KEY, JSON.stringify(value), true).then(() => onSaved(false), () => onSaved(true));
  };

  const start = async (initial: LoginQueue) => {
    if (runner.current) return;
    const running = new SerialLogins();
    runner.current = running;
    let last: LoginQueue | null = null;
    try {
      await running.run(initial, async (method, id, signal) => {
        const account = live.current.get(id);
        if (!account) return 'missing';
        if (!needsQueuedLogin(account)) return 'skipped';
        const result = await runQueuedLogin(method, id, signal);
        if (result === 'completed') {
          void refresh().catch(() => {
            // The account store exposes its load error and its own retry control.
          });
          void emitAccountsChanged({ platformId: 'codex', reason: 'reauthorization' });
        }
        return result;
      }, (value, id) => {
        if (last !== value) {
          last = value;
          checkpoint(value);
        }
        if (!mounted.current) return;
        setActive(id);
        setQueue(value);
        setStopping(false);
        if (id) setPage(Math.floor(value.rows.findIndex(row => row.id === id) / PAGE));
        if (!value.rows.length) setOpen(false);
      });
    } finally {
      runner.current = null;
    }
  };

  const interrupt = (action: Interruption) => {
    if (!runner.current) return;
    setStopping(true);
    runner.current.interrupt(action);
  };
  const close = () => {
    interrupt('pause');
    setOpen(false);
  };
  const rows = queue?.rows ?? [];
  const failed = rows.filter(failedLogin);
  const pending = rows.filter(row => row.result === 'pending').length;
  const resumable = pending > 0 || failed.length > 0;
  const pages = Math.ceil(rows.length / PAGE);
  const completed = rows.filter(row => row.result === 'completed').length;
  const current = active && accountsById.get(active);
  const title = t('codex.loginQueue.title');
  const rowName = (account: CodexAccount) => {
    const name = resolveCodexAccountDisplayName(account);
    const label = mask(name);
    const email = account.email && account.email !== name ? mask(account.email) : '';
    return <span className="codex-login-queue-name">
      <b title={label}>{label}</b>
      <CodexAccountPlanBadge account={account} />
      {email && <span title={email}>{email}</span>}
      {account.account_note && <span title={mask(account.account_note)}>{mask(account.account_note)}</span>}
    </span>;
  };

  if (!open && !chosen.length && !resumable && !saveFailed) return null;
  return <>
    <button className="btn btn-secondary" type="button" onClick={() => {
      if (!resumable && !saveFailed) setQueue(newLoginQueue(chosen));
      setOpen(true);
      setPage(0);
    }}>
      <KeyRound size={14} />{title} ({resumable ? pending + failed.length : chosen.length})
    </button>
    {open && queue && createPortal(
      <div className="modal-overlay codex-login-queue-overlay">
        <DialogFrame className="modal codex-login-queue" title={title} onClose={close}>
          <div className="modal-body">
            <div className="codex-login-queue-toolbar">
              <SingleSelectDropdown variant="compact" ariaLabel={t('accounts.oauth.method')} disabled={!!active}
                options={[{ value: 'client', label: t('codex.tempLogin.tab') },
                  { value: 'browser', label: t('common.shared.oauth.browserAuth') }]}
                value={queue.method} onChange={value => setQueue({ ...queue, method: value === 'browser' ? 'browser' : 'client' })} />
              <span>{t('codex.loginQueue.progress', { total: rows.length, completed, failed: failed.length,
                skipped: rows.length - pending - completed - failed.length })}</span>
            </div>
            <p className="codex-login-queue-hint">{t('codex.loginQueue.hint')}</p>
            {saveFailed && <div className="codex-login-queue-toolbar">
              <ModalErrorMessage message={t('codex.loginQueue.saveError')} />
              <button type="button" className="btn btn-secondary" onClick={() => checkpoint(queue)}>{t('common.retry')}</button>
            </div>}
            {current && <div className="codex-login-queue-current" aria-live="polite">
              {rowName(current)}<span>{t(stopping ? 'common.loading' : 'common.shared.oauth.waiting')}</span>
            </div>}
            {rows.slice(page * PAGE, (page + 1) * PAGE).map(row => {
              const account = accountsById.get(row.id);
              const status = t(active === row.id ? 'common.shared.oauth.waiting' : messages[row.result]);
              return <div key={row.id} className="codex-login-queue-row">
                {account ? rowName(account) : <span>{t('instances.quota.accountMissing')}</span>}
                <span className={failedLogin(row) ? 'codex-login-queue-error' : undefined} title={status}>{status}</span>
              </div>;
            })}
            {pages > 1 && <div className="codex-login-queue-pages">
              <button className="btn btn-secondary" disabled={!page} onClick={() => setPage(page - 1)} aria-label={t('pagination.prev')}><ChevronLeft size={14} /></button>
              {page + 1} / {pages}
              <button className="btn btn-secondary" disabled={page + 1 >= pages} onClick={() => setPage(page + 1)} aria-label={t('pagination.next')}><ChevronRight size={14} /></button>
            </div>}
          </div>
          <div className="modal-footer">
            {resumable && <button type="button" className="btn btn-secondary" disabled={stopping} onClick={() => {
              if (active) interrupt('cancel');
              else { checkpoint(newLoginQueue([])); setQueue(null); setOpen(false); }
            }}>{t('common.cancel')}</button>}
            {active ? <>
              <button type="button" className="btn btn-secondary" disabled={stopping} onClick={() => interrupt('skip')}>{t('codex.modelConfig.actions.skipped')}</button>
              <button type="button" className="btn btn-primary" disabled={stopping} onClick={() => interrupt('pause')}>{t('common.recycleJob.pause')}</button>
            </> : pending ? (
              <button type="button" className="btn btn-primary" onClick={() => void start(queue)}>
                {t(pending === rows.length ? 'codex.loginQueue.start' : 'common.recycleJob.resume')}
              </button>
            ) : failed.length ? (
              <button type="button" className="btn btn-primary" onClick={() => void start(retryFailedLogins(queue))}>{t('common.recycleJob.retryFailed')}</button>
            ) : <button type="button" className="btn btn-primary" onClick={close}>{t('common.close')}</button>}
          </div>
        </DialogFrame>
      </div>, document.body)}
  </>;
}
