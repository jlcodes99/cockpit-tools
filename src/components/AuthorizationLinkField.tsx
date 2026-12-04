import { Check, Copy } from 'lucide-react';
import { useEffect, useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ModalErrorMessage, useModalErrorState } from './ModalErrorMessage';
import './AuthorizationLinkField.css';

export function AuthorizationLinkField({ url, disabled = false }: { url: string; disabled?: boolean }) {
  const { t } = useTranslation();
  const fieldId = useId();
  const [copiedUrl, setCopiedUrl] = useState('');
  const error = useModalErrorState();
  const copied = Boolean(url) && copiedUrl === url;
  const copyLabel = t(copied ? 'common.copied' : 'common.copy');

  useEffect(() => {
    if (!copiedUrl) return;
    const timeout = window.setTimeout(() => setCopiedUrl(''), 1200);
    return () => window.clearTimeout(timeout);
  }, [copiedUrl]);

  async function copy() {
    error.clear();
    try {
      await navigator.clipboard.writeText(url);
      setCopiedUrl(url);
    } catch {
      setCopiedUrl('');
      error.report(t('common.shared.export.copyFailed'));
    }
  }

  return (
    <div className="oauth-link">
      <label className="oauth-url-label" htmlFor={fieldId}>{t('accounts.oauth.linkLabel')}</label>
      <div className="oauth-url-box authorization-link-field">
        <input id={fieldId} type="text" dir="ltr" value={url} title={url} readOnly spellCheck={false} />
        <button
          className="btn btn-secondary authorization-link-field-copy"
          type="button"
          onClick={() => void copy()}
          disabled={disabled || !url}
          title={copyLabel}
          aria-label={copyLabel}
        >
          {copied ? <Check size={16} /> : <Copy size={16} />}
        </button>
      </div>
      <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
    </div>
  );
}
