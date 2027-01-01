import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { Check, Copy } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ExternalAuthorizationAction } from '../authorization/ExternalAuthorizationAction';
import { ModalErrorMessage } from '../ModalErrorMessage';

interface Props {
  accountId?: string;
  url: string;
  label: string;
  variant: 'primary' | 'secondary';
  disabled: boolean;
  waitingForCode?: boolean;
  prepareLink?: () => Promise<string | undefined>;
  onOpen: (browserId: string | null) => Promise<void>;
}

export function AntigravityAuthorizationActions({
  accountId, url, label, variant, disabled, waitingForCode, prepareLink, onOpen,
}: Props) {
  const { t } = useTranslation();
  const [feedback, setFeedback] = useState<{ link: string; copied: boolean }>();
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const copying = useRef(false);
  useEffect(() => () => clearTimeout(timer.current), []);

  const copy = async () => {
    if (disabled || copying.current) return;
    copying.current = true;
    clearTimeout(timer.current);
    setFeedback(undefined);
    try {
      const link = url || await prepareLink?.();
      if (!link) return;
      try {
        await writeText(link);
        setFeedback({ link, copied: true });
        timer.current = setTimeout(() => setFeedback(undefined), 1500);
      } catch {
        setFeedback({ link, copied: false });
      }
    } finally {
      copying.current = false;
    }
  };

  const result = feedback?.link === url ? feedback.copied : undefined;
  const copyLabel = t('common.shared.oauth.copyAuthLink');
  return (
    <div className="antigravity-oauth-actions">
      <ExternalAuthorizationAction
        platform="antigravity" accountId={accountId} label={label} variant={variant}
        onOpen={onOpen} onCopyLink={copy} disabled={disabled || waitingForCode}
      />
      <button type="button" className="btn btn-secondary antigravity-copy-auth-link"
        disabled={disabled || (!url && !prepareLink)} title={copyLabel} onClick={copy}>
        {result ? <Check size={16} /> : <Copy size={16} />}
        <span aria-live="polite">{result ? t('common.copied') : copyLabel}</span>
      </button>
      {result === false && <ModalErrorMessage message={t('common.shared.oauth.copyAuthFailed')} />}
    </div>
  );
}
