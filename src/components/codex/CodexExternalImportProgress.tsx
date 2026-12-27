import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, CircleAlert, Copy, Minimize2, RefreshCw, X } from 'lucide-react';
import { useClipboardFeedback } from '../../hooks/useClipboardFeedback';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { isExternalImportRunning, type ExternalImportProgressState } from '../../hooks/useProviderAccountsPage';
import { ModalErrorMessage } from '../ModalErrorMessage';
import './CodexExternalImportProgress.css';

type Props = {
  progress: ExternalImportProgressState;
  onClose: () => void;
  onViewAccounts: () => void;
  reloadGroups: () => Promise<void>;
  maskAccountText: (text: string) => string;
};

export function CodexExternalImportProgress({
  progress, onClose, onViewAccounts, maskAccountText, reloadGroups,
}: Props) {
  const { t } = useTranslation();
  const [collapsed, setCollapsed] = useState(false);
  const dialog = useRef<HTMLDivElement>(null);
  const running = isExternalImportRunning(progress.status);
  const { providerSyncError, syncError } = progress;
  const [groupFailure, setGroupFailure] = useState<string | null>(null);
  const groupError = groupFailure === null ? null : groupFailure || t('common.failed');
  const [retry, setRetry] = useState(0);
  const groupAlert = useRef<HTMLDivElement>(null);
  useEffect(() => {
    setGroupFailure(null);
    if (running || progress.success === 0) return;
    let active = true;
    // A layout remount or StrictMode replay can dispose this render before
    // the read starts. Only the current result may report a group error.
    queueMicrotask(() => {
      if (active) void reloadGroups().catch(error => {
        if (active) setGroupFailure(String(error).replace(/^Error:\s*/, '').trim());
      });
    });
    return () => { active = false; };
  }, [progress, running, reloadGroups, retry]);
  useEffect(() => {
    if (groupError && !collapsed) groupAlert.current?.scrollIntoView({ block: 'nearest' });
  }, [groupError, collapsed]);
  const hide = () => running ? setCollapsed(true) : onClose();
  useEscCloseTopmost(!collapsed, hide, dialog);
  useModalFocusTrap(dialog, !collapsed);
  const title = t('common.shared.externalImport.titleCodex');
  const percent = Math.max(0, Math.min(100, Math.round(progress.progress)));
  const syncWarning = [providerSyncError, syncError && t('codex.importApiService.syncFailed', { error: syncError })]
    .filter(Boolean).join('\n');
  const status = (syncWarning || groupError) && progress.status === 'success' ? 'partial' : progress.status;
  const message = status === 'partial' ? t('common.shared.externalImport.statusPartial') : progress.message;
  const icon = running ? <RefreshCw size={16} className="loading-spinner" />
    : status === 'success' ? <Check size={16} /> : <CircleAlert size={16} />;

  if (collapsed) {
    return (
      <div className={`codex-external-import-summary is-${status}`}>
        {icon}
        <strong>{title}</strong>
        <span role="status" title={groupError || syncWarning || message}>{groupError || syncWarning || message}</span>
        <button type="button" className="btn btn-secondary btn-sm" onClick={() => setCollapsed(false)}>
          {t('common.detail')}
        </button>
      </div>
    );
  }

  const labels = {
    receiving: t('common.shared.externalImport.stepReceive'),
    fetching: t('common.shared.externalImport.stepFetch'),
    parsing: t('common.shared.externalImport.stepParse'),
    importing: t('common.shared.externalImport.stepImport'),
    activating: t('common.shared.switchAccount'),
    refreshing: t('common.shared.externalImport.stepRefresh'),
  };

  return (
    <div className="modal-overlay">
      <div className="modal-content codex-external-import-modal" role="dialog" aria-modal="true"
        aria-labelledby="codex-external-import-title" tabIndex={-1} ref={dialog}>
        <div className="modal-header">
          <h2 id="codex-external-import-title">{title}</h2>
          {running ? (
            <button type="button" className="btn btn-secondary btn-sm" onClick={hide}>
              <Minimize2 size={14} />{t('codex.batchImport.runInBackground')}
            </button>
          ) : (
            <button type="button" className="modal-close" onClick={onClose} aria-label={t('common.close')}>
              <X size={18} />
            </button>
          )}
        </div>
        <div className="modal-body codex-external-import-body">
          <div className={`codex-external-import-status is-${status}`} role={status === 'error' ? 'alert' : 'status'}>
            {icon}<strong>{message}</strong>
          </div>
          {running && (
            <div className="codex-external-import-progress-track" role="progressbar" aria-label={title}
              aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
              <div style={{ width: percent + '%' }} />
            </div>
          )}
          {progress.total > 0 && (
            <dl className="codex-external-import-stats">
              <div><dt>{t('common.shared.externalImport.total')}</dt><dd>{progress.total}</dd></div>
              <div><dt>{t('common.shared.externalImport.success')}</dt><dd>{progress.success}</dd></div>
              <div><dt>{t('common.shared.externalImport.failed')}</dt><dd>{progress.failed}</dd></div>
            </dl>
          )}
          <ol className="codex-external-import-steps">
            {progress.steps.map((step, index) => {
              const last = index === progress.steps.length - 1;
              const failed = last && progress.status === 'error';
              const partial = (step === 'importing' && (progress.failed > 0 || providerSyncError))
                || (step === 'refreshing' && (syncError || groupError));
              const state = failed ? 'error' : last && running ? 'active' : partial ? 'partial' : 'done';
              return (
                <li className={`codex-external-import-step is-${state}`} key={step}
                  aria-current={state === 'active' ? 'step' : undefined}>
                  {state === 'done' ? <Check size={15} /> : state === 'active'
                    ? <RefreshCw size={14} className="loading-spinner" /> : <CircleAlert size={15} />}
                  <span>{labels[step]}</span>
                </li>
              );
            })}
          </ol>
          {progress.failures.length > 0 && (
            <ImportErrors failures={progress.failures} mask={maskAccountText} />
          )}
          {groupError && (
            <div className="codex-external-import-group-error" role="alert" ref={groupAlert}>
              <span>{t('accounts.groups.refresh')} · {groupError}</span>
              <button type="button" className="btn btn-secondary btn-sm" onClick={() => setRetry(n => n + 1)}>
                {t('common.retry')}
              </button>
            </div>
          )}
          {syncWarning && <ModalErrorMessage message={syncWarning} />}
        </div>
        {!running && (
          <div className="modal-footer">
            <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.close')}</button>
            <button type="button" className="btn btn-primary" onClick={onViewAccounts}>
              {t('common.shared.externalImport.viewAccounts')}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

function ImportErrors({ failures, mask }: {
  failures: ExternalImportProgressState['failures'];
  mask: Props['maskAccountText'];
}) {
  const { t } = useTranslation();
  const { copy, copied, failed } = useClipboardFeedback();
  const copyErrors = () => {
    const text = failures.map(item => `${item.index}. ${item.label}: ${item.error}`).join('\n');
    void copy('failures', text);
  };
  return (
    <section className="codex-external-import-errors">
      <div className="codex-external-import-errors-head">
        <strong>{t('common.shared.externalImport.errorsTitle')}</strong>
        <button type="button" className="btn btn-secondary btn-sm" onClick={copyErrors}>
          {copied ? <Check size={13} /> : <Copy size={13} />}
          {copied ? t('common.shared.externalImport.copied') : t('common.shared.externalImport.copyErrors')}
        </button>
      </div>
      <ModalErrorMessage message={failed ? t('common.copyFailed') : null} />
      {failures.map(item => (
        <div className="codex-external-import-error" key={item.index}>
          <span>{item.index}. {mask(item.label)}</span>
          <span>{item.error}</span>
        </div>
      ))}
    </section>
  );
}
