import { useId, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { AlertTriangle, Check, CheckCircle2, CircleAlert, Copy, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import { ModalErrorMessage } from './ModalErrorMessage';
import './DiagnosticDialog.css';

interface DiagnosticDialogProps {
  title: string;
  subjectLabel?: string;
  subject?: string;
  badge?: ReactNode;
  context?: ReactNode;
  copyText?: string;
  primaryAction?: ReactNode;
  children: ReactNode;
  closeLabel?: string;
  onClose: () => void;
}

export function DiagnosticDialog({
  title, subjectLabel, subject, badge, context, copyText, primaryAction, children, closeLabel, onClose,
}: DiagnosticDialogProps) {
  const { t } = useTranslation();
  const titleId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle');
  useModalFocusTrap(dialog, true);
  useEscCloseTopmost(true, onClose, dialog);

  const handleCopy = async () => {
    if (!copyText) return;
    setCopyState('idle');
    try {
      await navigator.clipboard.writeText(copyText);
      setCopyState('copied');
    } catch {
      setCopyState('failed');
    }
  };

  return createPortal(
    <div className="modal-overlay">
      <div className={`modal diagnostic-dialog${subject == null ? ' diagnostic-dialog-compact' : ''}`} ref={dialog} role="dialog" aria-modal="true" aria-labelledby={titleId} tabIndex={-1} onClick={(event) => event.stopPropagation()}>
        <div className="modal-header">
          <div className="diagnostic-dialog-heading">
            <span className="diagnostic-dialog-icon" aria-hidden="true"><CircleAlert size={18} /></span>
            <h2 id={titleId}>{title}</h2>
          </div>
          <button type="button" className="modal-close" aria-label={t('common.close')} onClick={onClose}><X size={20} /></button>
        </div>
        <div className="modal-body diagnostic-dialog-content">
          {subject != null && (
            <div className="diagnostic-dialog-subject">
              <div className="diagnostic-dialog-identity">
                {subjectLabel && <span className="diagnostic-dialog-subject-label">{subjectLabel}</span>}
                <strong title={subject}>{subject}</strong>
                {badge}
              </div>
              {context && <div className="diagnostic-dialog-context">{context}</div>}
            </div>
          )}
          {children}
          <ModalErrorMessage message={copyState === 'failed' ? t('common.shared.export.copyFailed') : null} position="bottom" />
        </div>
        <div className="modal-footer">
          {copyText && (
            <button type="button" className="btn btn-secondary" onClick={() => void handleCopy()}>
              {copyState === 'copied' ? <Check size={16} /> : <Copy size={16} />}
              {t(copyState === 'copied' ? 'common.copied' : 'common.copy')}
            </button>
          )}
          <button type="button" className={`btn ${primaryAction ? 'btn-secondary' : 'btn-primary'}`} onClick={onClose}>{closeLabel ?? t('common.close')}</button>
          {primaryAction}
        </div>
      </div>
    </div>,
    document.body,
  );
}

export function OperationErrorDialog({ message, title, onClose, primaryAction }: {
  message?: string | null;
  title?: string;
  onClose: () => void;
  primaryAction?: ReactNode;
}) {
  const { t } = useTranslation();
  if (!message) return null;
  return (
    <DiagnosticDialog title={title ?? t('common.operationFailedTitle')} onClose={onClose} primaryAction={primaryAction}>
      <div className="diagnostic-dialog-message" role="alert">{message}</div>
    </DiagnosticDialog>
  );
}

export function DiagnosticStatus({ title, children, success = false }: { title: string; children?: ReactNode; success?: boolean }) {
  const Icon = success ? CheckCircle2 : AlertTriangle;
  return (
    <section className={`diagnostic-dialog-status${success ? ' is-success' : ''}`}>
      <h3><Icon size={16} aria-hidden="true" />{title}</h3>
      {children && <div className="diagnostic-dialog-status-text">{children}</div>}
    </section>
  );
}

export function DiagnosticText({ label, text }: { label: string; text: string }) {
  return (
    <div className="diagnostic-dialog-evidence">
      <h3>{label}</h3>
      <pre>{text}</pre>
    </div>
  );
}
