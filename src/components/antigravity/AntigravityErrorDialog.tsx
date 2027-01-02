import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, Copy, Link2 } from 'lucide-react';
import { DiagnosticDialog } from '../DiagnosticDialog';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { ExternalAuthorizationAction } from '../authorization/ExternalAuthorizationAction';
import { parseAntigravityFailure, type AntigravityFailure } from '../../utils/antigravityCliError';
import './AntigravityErrorDialog.css';

type Props = Partial<AntigravityFailure> & { accountId?: string | null };

export function AntigravityErrorActions({ message, accountId, validationUrl, appealUrl }: Props) {
  const { t } = useTranslation();
  const [feedback, setFeedback] = useState<string>();
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const sequence = useRef(0);
  useEffect(() => {
    setFeedback(undefined);
    return () => {
      sequence.current++;
      clearTimeout(timer.current);
    };
  }, [message, validationUrl, appealUrl, accountId]);

  const copy = async (value: string) => {
    const id = ++sequence.current;
    clearTimeout(timer.current);
    setFeedback(undefined);
    try {
      await navigator.clipboard.writeText(value);
      if (sequence.current !== id) return;
      setFeedback(value);
      timer.current = setTimeout(() => setFeedback(undefined), 1800);
    } catch {
      if (sequence.current === id) setFeedback('');
    }
  };

  const copyButton = (value: string, label: string, Icon = Link2) => (
    <button type="button" className="btn btn-secondary" onClick={() => void copy(value)} title={label}>
      {feedback === value ? <Check size={16} /> : <Icon size={16} />}
      <span>{feedback === value ? t('common.copied') : label}</span>
    </button>
  );
  if (!message && !validationUrl && !appealUrl) return null;
  return (
    <div className="antigravity-error-actions">
      {message && copyButton(message, t('common.shared.oauth.copyError'), Copy)}
      {validationUrl && copyButton(validationUrl, t('wakeup.errorUi.copyValidationUrl'))}
      {appealUrl && copyButton(appealUrl, t('wakeup.errorUi.copyAppealUrl'))}
      {validationUrl && <ExternalAuthorizationAction platform="antigravity" accountId={accountId}
        url={validationUrl} label={t('wakeup.errorUi.completeVerification')} />}
      {appealUrl && <ExternalAuthorizationAction platform="antigravity" accountId={accountId}
        url={appealUrl} label={t('wakeup.errorUi.submitAppeal')} />}
      {feedback === '' && <ModalErrorMessage message={t('common.shared.export.copyFailed')} />}
    </div>
  );
}

interface ErrorMessageProps {
  message: string;
  accountId?: string | null;
  onTryLegacy?: () => void;
}

export function AntigravityErrorMessage({ message, accountId, onTryLegacy }: ErrorMessageProps) {
  const { t } = useTranslation();
  const detail = parseAntigravityFailure(message);
  const summary = detail.validationUrl ? t('accounts.status.needsReauthTooltip')
    : /not currently available in your location|\bUNSUPPORTED_LOCATION\b/i.test(detail.message) ? t('accounts.oauth.diagnostic.region')
    : null;
  return <>
    <div className="diagnostic-dialog-message" role="alert">{summary || detail.message}</div>
    {summary && detail.message && detail.message !== summary && (
      <div className="diagnostic-dialog-message antigravity-auth-original">{detail.message}</div>
    )}
    <AntigravityErrorActions accountId={accountId} {...detail} />
    {onTryLegacy && (
      <div className="antigravity-auth-alternative">
        <span>{t('accounts.oauth.legacyWarning')}</span>
        <button type="button" className="btn btn-secondary" onClick={onTryLegacy}>
          {t('accounts.oauth.tryLegacy')}
        </button>
      </div>
    )}
  </>;
}

export function AntigravityErrorDialog({ message, accountId, title, onClose, primaryAction, onTryLegacy }: {
  message?: string | null;
  accountId?: string | null;
  title?: string;
  onClose: () => void;
  primaryAction?: ReactNode;
  onTryLegacy?: () => void;
}) {
  const { t } = useTranslation();
  if (!message) return null;
  return (
    <DiagnosticDialog title={title ?? t('common.operationFailedTitle')} onClose={onClose} primaryAction={primaryAction}>
      <AntigravityErrorMessage message={message} accountId={accountId} onTryLegacy={onTryLegacy} />
    </DiagnosticDialog>
  );
}
