import { useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { ArrowRight, CheckCircle2, Info, RefreshCw, Settings2, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';

export type OrcaCodexOperation = 'add' | 'sync';

export interface OrcaCodexConfirmation {
  operation: OrcaCodexOperation;
  accountLabel?: string;
  accountPlanBadge?: ReactNode;
  cancel: () => void;
  confirm: (remember: boolean) => Promise<void>;
}

function formatSwitchError(failure: unknown): string {
  if (failure instanceof Error) return failure.message;
  if (failure && typeof failure === 'object' && 'message' in failure && typeof failure.message === 'string') {
    return failure.message;
  }
  return String(failure);
}

export function OrcaCodexSwitchConfirmation({
  operation,
  accountLabel,
  accountPlanBadge,
  cancel,
  confirm,
}: OrcaCodexConfirmation) {
  const { t } = useTranslation();
  const [remember, setRemember] = useState(false);
  const [busy, setBusy] = useState(false);
  const error = useModalErrorState();
  const dialog = useRef<HTMLFormElement>(null);
  const title = t('orca.codexNative.title');
  const action = t(operation === 'add' ? 'orca.codexNative.addAction' : 'orca.codexNative.syncAction');

  useEscCloseTopmost(!busy, cancel, dialog);
  useModalFocusTrap(dialog, true);

  const submit = async () => {
    if (busy) return;
    error.clear();
    setBusy(true);
    try {
      await confirm(remember);
    } catch (failure) {
      error.report(formatSwitchError(failure));
    } finally {
      setBusy(false);
    }
  };

  return createPortal(
    <div className="modal-overlay orca-modal-overlay">
      <form
        ref={dialog}
        className="modal orca-dialog orca-codex-consent-dialog"
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="orca-codex-consent-title"
        aria-describedby="orca-codex-consent-description"
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <div className="modal-header orca-dialog-header">
          <div className="orca-dialog-title-wrap">
            <span className="orca-dialog-title-icon" aria-hidden="true"><Settings2 size={17} /></span>
            <h2 id="orca-codex-consent-title" title={title}>{title}</h2>
          </div>
          <button className="modal-close" type="button" onClick={cancel} disabled={busy} aria-label={t('common.close')}>
            <X size={16} />
          </button>
        </div>
        <div className="modal-body orca-dialog-body orca-codex-consent-body">
          <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
          {accountLabel && (
            <div className="orca-codex-consent-account">
              <span className="orca-codex-consent-driver">Codex</span>
              <strong className="orca-codex-consent-account-name" title={accountLabel}>
                {accountLabel}
              </strong>
              {accountPlanBadge}
            </div>
          )}
          <div id="orca-codex-consent-description" className="orca-codex-consent-copy">
            <p className="orca-codex-consent-reason">{t('orca.codexNative.reason')}</p>
            <div className="orca-codex-consent-card">
              <div className="orca-codex-consent-card-head">
                <code className="orca-codex-consent-path">~/.codex/config.toml</code>
                <code className="orca-codex-consent-key">model_provider</code>
              </div>
              <div className="orca-codex-consent-provider">
                <span className="orca-codex-consent-chip is-from">
                  {t('orca.codexNative.customProvider')}
                </span>
                <ArrowRight size={14} className="orca-codex-consent-arrow" aria-hidden="true" />
                <span className="orca-codex-consent-chip is-to">
                  <CheckCircle2 size={13} aria-hidden="true" />
                  <strong>OpenAI</strong>
                  <code>openai</code>
                </span>
              </div>
              <div className="orca-codex-consent-notes">
                <p className="orca-codex-consent-impact">
                  <Info size={14} aria-hidden="true" />
                  <span>{t('orca.codexNative.description')}</span>
                </p>
              </div>
            </div>
          </div>
          <label className="orca-codex-consent-remember">
            <input
              type="checkbox"
              checked={remember}
              disabled={busy}
              onChange={(event) => setRemember(event.target.checked)}
            />
            <span>{t('orca.codexNative.remember')}</span>
          </label>
        </div>
        <div className="modal-footer orca-dialog-footer orca-codex-consent-footer">
          <div className="orca-codex-consent-actions">
            <button
              type="button"
              className="btn btn-secondary"
              disabled={busy}
              onClick={cancel}
            >
              <span>{t('common.cancel')}</span>
            </button>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={busy}
              aria-busy={busy}
            >
              {busy && (
                <RefreshCw size={14} className="loading-spinner" aria-hidden="true" />
              )}
              <span>{action}</span>
            </button>
          </div>
        </div>
      </form>
    </div>,
    document.body,
  );
}
