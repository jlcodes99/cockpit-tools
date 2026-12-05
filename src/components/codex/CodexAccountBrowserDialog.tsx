import { useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { useCodexBrowserPreference } from '../../hooks/useCodexBrowserPreference';
import { codexBrowserErrorKey, openCodexBrowserLink } from '../../services/codexService';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { CodexAuthorizationBrowserButton } from './CodexAuthorizationBrowserButton';

const CHATGPT_HOMEPAGE = 'https://chatgpt.com/';

export function CodexAccountBrowserDialog({ accountId, accountLabel, onClose }: {
  accountId: string;
  accountLabel: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const title = useId();
  const linkField = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const opening = useRef(false);
  const [busy, setBusy] = useState(false);
  const [link, setLink] = useState('');
  const [linkError, setLinkError] = useState<string | null>(null);
  const error = useModalErrorState();
  const preference = useCodexBrowserPreference(true, accountId, () => error.report(t('codex.oauth.browser.saveFailed')));
  useEscCloseTopmost(true, onClose, dialog);
  useModalFocusTrap(dialog, true);
  useModalScrollLock(true);

  const open = async () => {
    if (opening.current) return;
    opening.current = true;
    setBusy(true);
    setLinkError(null);
    error.clear();
    try {
      await openCodexBrowserLink(preference.browser?.id ?? null, link.trim() || CHATGPT_HOMEPAGE);
    } catch (failure) {
      const key = codexBrowserErrorKey(failure);
      if (key === 'codex.oauth.browser.invalidLink') {
        setLinkError(t(key));
        input.current?.focus();
      } else {
        error.report(t(key));
      }
    } finally {
      opening.current = false;
      setBusy(false);
    }
  };

  return createPortal(
    <div className="modal-overlay">
      <div ref={dialog} className="modal codex-account-browser-dialog" role="dialog" aria-modal="true"
        aria-labelledby={title} tabIndex={-1}>
        <div className="modal-header">
          <h2 id={title}>{t('codex.oauth.browser.accountAction')}</h2>
          <button type="button" className="modal-close" onClick={onClose} aria-label={t('common.close')}>
            <X size={18} />
          </button>
        </div>
        <div className="modal-body">
          <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
          <p className="codex-account-browser-account" title={accountLabel}>{accountLabel}</p>
          <label htmlFor={linkField}>{t('accounts.oauth.linkLabel')}</label>
          <input ref={input} id={linkField} className="codex-account-browser-link" type="url"
            value={link} placeholder={t('codex.oauth.browser.linkPlaceholder')}
            aria-invalid={Boolean(linkError)} aria-describedby={linkError ? `${linkField}-error` : undefined}
            onChange={(event) => { setLink(event.currentTarget.value); setLinkError(null); error.clear(); }} />
          {linkError && <p id={`${linkField}-error`} className="codex-oauth-browser-error" role="alert">{linkError}</p>}
        </div>
        <div className="modal-footer">
          <CodexAuthorizationBrowserButton
            label={t(link.trim() ? 'common.shared.oauth.openBrowser' : 'codex.oauth.browser.openHomepage')}
            busy={busy}
            browser={preference.browser}
            remember={preference.remember}
            onSelect={(browser) => { error.clear(); preference.select(browser); }}
            onRemember={(remember) => { error.clear(); preference.setRemember(remember); }}
            onOpenAuthorization={() => void open()}
          />
        </div>
      </div>
    </div>, document.body,
  );
}
