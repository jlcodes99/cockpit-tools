import { useId, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Play, X } from 'lucide-react';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { useCodexAccountStore } from '../../stores/useCodexAccountStore';
import { acpSource, type AcpCodexPlatform } from '../../services/acpCodexService';
import { CodexLaunchPreviewModal } from './CodexLaunchPreviewModal';
import { ModalErrorMessage } from '../ModalErrorMessage';
import '../ClientLaunchDialog.css';

interface Props {
  platform: AcpCodexPlatform;
  accountId: string;
  accountLabel: string;
  maskAccountText: (value: string) => string;
  badge?: ReactNode;
  onLaunchOriginal?: () => Promise<void>;
  onOpenCliLogin?: () => void;
  onClose: () => void;
}

export function CodexPlatformLaunch({ platform, accountId, accountLabel, badge, onLaunchOriginal, onOpenCliLogin, onClose }: Props) {
  const { t } = useTranslation();
  const [codex, setCodex] = useState(!onLaunchOriginal);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const dialog = useRef<HTMLDivElement>(null);
  const titleId = useId();
  useModalFocusTrap(dialog, !codex);
  useEscCloseTopmost(!codex, () => { if (!busy) onClose(); });
  const saved = useCodexAccountStore(s => s.accounts.find(item => {
    const source = acpSource(item);
    return source?.platform === platform && source.sourceId === accountId;
  }));
  if (codex) {
    const account = saved ?? {
      id: platform + ':' + accountId, email: accountLabel, account_name: accountLabel,
      auth_mode: 'apikey' as const, api_provider_id: platform + '_acp', api_instance_access_mode: 'gateway' as const,
      api_credential_kind: platform + '_acp', api_credential_ref: accountId,
      tokens: { id_token: '', access_token: '' }, created_at: 0, last_used: 0,
    };
    return <CodexLaunchPreviewModal account={account} accountLabel={accountLabel}
      onClose={onClose} onExecute={async () => false} />;
  }
  const launch = async () => {
    setBusy(true);
    try { await onLaunchOriginal?.(); onClose(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  };
  return createPortal(<div className="modal-overlay">
    <div className="modal client-launch-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId} ref={dialog} tabIndex={-1}>
      <div className="modal-header"><h2 id={titleId}>{t('instances.launchDialog.title')}</h2>
        <button type="button" className="modal-close" disabled={busy} aria-label={t('common.close')} onClick={onClose}><X /></button>
      </div>
      <div className="modal-body">
        <div className="client-launch-account">{renderPlatformIcon(platform, 18)}<strong className="codex-platform-name" title={accountLabel}>{accountLabel}</strong>{badge}</div>
        <ModalErrorMessage message={error} />
      </div>
      <div className="modal-footer">
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => {
          if (onOpenCliLogin) { onClose(); onOpenCliLogin(); }
          else setCodex(true);
        }}>
          {renderPlatformIcon('codex', 16)}{onOpenCliLogin ? t('nav.codebuddyCli') : t('codex.launchPreview.title')}
        </button>
        <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void launch()}><Play size={16} />{getPlatformLabel(platform, t)}</button>
      </div>
    </div>
  </div>, document.body);
}
