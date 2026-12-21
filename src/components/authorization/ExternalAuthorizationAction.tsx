import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAuthorizationBrowserPreference } from '../../hooks/useAuthorizationBrowserPreference';
import { browserErrorKey, openAuthorizationLink } from '../../services/authorizationBrowserService';
import { AuthorizationBrowserButton } from './AuthorizationBrowserButton';
import { OperationErrorDialog } from '../DiagnosticDialog';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';

interface Props {
  platform: string;
  accountId?: string | null;
  url?: string;
  label?: string;
  disabled?: boolean;
  variant?: 'primary' | 'secondary';
  onCopyLink?: () => void;
  onOpen?: (browserId: string | null) => Promise<void>;
}

export function ExternalAuthorizationAction({
  platform, accountId = null, url, label, disabled, variant, onOpen, onCopyLink,
}: Props) {
  const { t } = useTranslation();
  const error = useModalErrorState();
  const pending = useRef(false);
  const [opening, setOpening] = useState(false);
  const preference = useAuthorizationBrowserPreference(
    true, accountId, () => error.report(t('common.shared.authorizationBrowser.saveFailed')), platform,
  );

  const open = async () => {
    if (pending.current || (!url && !onOpen)) return;
    pending.current = true;
    setOpening(true);
    error.clear();
    const browserId = preference.browser?.id ?? null;
    try {
      if (onOpen) await onOpen(browserId);
      else if (url) await openAuthorizationLink(browserId, url);
    } catch (reason) {
      error.report(t(browserErrorKey(reason)));
    } finally {
      pending.current = false;
      setOpening(false);
    }
  };

  return (
    <div className="authorization-browser-container">
      <AuthorizationBrowserButton
        label={label ?? t('common.shared.oauth.openBrowser')}
        busy={opening}
        disabled={disabled}
        variant={variant}
        browser={preference.browser}
        remember={preference.remember}
        rememberLabel={accountId ? undefined : t('common.shared.authorizationBrowser.rememberPlatform')}
        onSelect={(browser) => { error.clear(); preference.select(browser); }}
        onRemember={(remember) => { error.clear(); preference.setRemember(remember); }}
        onCopyLink={onCopyLink}
        onOpenAuthorization={() => void open()}
      />
      {platform === 'antigravity'
        ? <OperationErrorDialog message={error.message} onClose={error.clear} />
        : <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />}
    </div>
  );
}
