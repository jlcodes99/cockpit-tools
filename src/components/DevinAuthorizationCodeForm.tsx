import { ExternalAuthorizationAction } from './authorization/ExternalAuthorizationAction';
import { openAuthorizationLink } from '../services/authorizationBrowserService';
import { Check, RefreshCw } from 'lucide-react';
import { useId, useRef, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { addWindsurfAccountWithDevinCode } from '../services/windsurfService';
import { AuthorizationLinkField } from './AuthorizationLinkField';
import { ModalErrorMessage, useModalErrorState } from './ModalErrorMessage';

function createAuthorizationUrl() {
  const url = new URL('https://app.devin.ai/auth/windsurf/show-auth-code');
  url.search = new URLSearchParams({
    prompt: 'select_account',
    state: crypto.randomUUID(),
    intent: 'windsurf',
    workflow: '',
    from: 'redirect',
  }).toString();
  return url.toString();
}

export function DevinAuthorizationCodeForm({ onAuthorized }: { onAuthorized: (accountId: string) => void }) {
  const { t } = useTranslation();
  const inputId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const pending = useRef(false);
  const [authorizationUrl, setAuthorizationUrl] = useState(createAuthorizationUrl);
  const [code, setCode] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [authorized, setAuthorized] = useState(false);
  const [codeRejected, setCodeRejected] = useState(false);
  const error = useModalErrorState();

  async function openAuthorizationPage(browserId: string | null) {
    error.clear();
    setCodeRejected(false);
    setAuthorized(false);
    await openAuthorizationLink(browserId, authorizationUrl);
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const authorizationCode = code.trim();
    if (!authorizationCode || pending.current) return;
    pending.current = true;
    setSubmitting(true);
    setAuthorized(false);
    setCodeRejected(false);
    error.clear();
    let accountId: string;
    try {
      accountId = await addWindsurfAccountWithDevinCode(authorizationCode);
    } catch (failure) {
      switch (failure) {
        case 'devin_desktop_code_rejected':
          setCodeRejected(true);
          error.report(t('windsurf.devinAuth.codeRejected'));
          inputRef.current?.focus({ preventScroll: true });
          break;
        case 'devin_desktop_request_failed':
          error.report(t('windsurf.devinAuth.requestFailed'));
          break;
        case 'devin_desktop_invalid_response':
          error.report(t('windsurf.devinAuth.invalidResponse'));
          break;
        default:
          error.report(t('common.shared.import.failedMsg', { error: String(failure) }));
      }
      return;
    } finally {
      pending.current = false;
      setSubmitting(false);
    }
    setCode('');
    setAuthorizationUrl(createAuthorizationUrl());
    setAuthorized(true);
    onAuthorized(accountId);
  }

  return (
    <form className="add-section" aria-busy={submitting} onSubmit={(event) => void submit(event)}>
      <p className="section-desc">{t('windsurf.devinAuth.desc')}</p>
      <AuthorizationLinkField key={authorizationUrl} url={authorizationUrl} disabled={submitting} />
      <ExternalAuthorizationAction platform="devin" variant="secondary"
        disabled={submitting} onOpen={openAuthorizationPage} />
      <div className="oauth-url-section">
        <label className="oauth-url-label" htmlFor={inputId}>{t('windsurf.devinAuth.codeLabel')}</label>
        <div className="oauth-url-box windsurf-devin-code-input">
          <input id={inputId} ref={inputRef} type="password" autoComplete="off" spellCheck={false}
            aria-invalid={codeRejected} value={code} readOnly={submitting} onChange={(event) => {
              setCode(event.target.value);
              setAuthorized(false);
              setCodeRejected(false);
              error.clear();
            }} />
        </div>
        {codeRejected && <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />}
      </div>
      <button className="btn btn-primary btn-full" type="submit" disabled={submitting || !code.trim()}>
        {submitting ? <RefreshCw size={16} className="loading-spinner" /> : <Check size={16} />}
        {submitting ? t('common.processing') : t('common.confirm')}
      </button>
      {!codeRejected && <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} position="bottom" />}
      {authorized && <div className="add-status success" role="status"><Check size={16} /><span>{t('common.shared.oauth.success')}</span></div>}
    </form>
  );
}
