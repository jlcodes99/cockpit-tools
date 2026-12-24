import { invoke } from '@tauri-apps/api/core';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { X } from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';

type KeyAction = 'status' | 'create' | 'revoke';

interface ServiceState {
  configured: boolean;
  requiresLocalhost: boolean;
  baseUrl: string | null;
  apiKey: string | null;
  modelIds: string[];
}

function service(action: KeyAction) {
  return invoke<ServiceState>('antigravity_api_service', { action });
}

export function AntigravityApiServiceDialog({
  onClose,
  onOpenGateway,
}: {
  onClose: () => void;
  onOpenGateway: () => void;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<ServiceState | null>(null);
  const [busy, setBusy] = useState(true);
  const [confirmRevoke, setConfirmRevoke] = useState(false);
  const [notice, setNotice] = useState<'failed' | 'copyFailed' | 'copied' | null>(null);
  useEscCloseTopmost(true, onClose, dialog);
  useModalFocusTrap(dialog, true);

  useEffect(() => {
    let active = true;
    void service('status')
      .then((result) => { if (active) setState(result); })
      .catch(() => { if (active) setNotice('failed'); })
      .finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, []);

  async function change(action: KeyAction) {
    setBusy(true);
    setNotice(null);
    try {
      setState(await service(action));
      setConfirmRevoke(false);
    } catch {
      setNotice('failed');
    } finally {
      setBusy(false);
    }
  }

  async function copy(value: string) {
    try {
      await writeText(value);
      setNotice('copied');
    } catch {
      setNotice('copyFailed');
    }
  }

  const { baseUrl, apiKey } = state ?? {};
  return (
    <div className="modal-overlay">
      <div ref={dialog} className="modal" role="dialog" aria-modal="true" aria-labelledby={titleId} tabIndex={-1}>
        <div className="modal-header">
          <h2 id={titleId}>{t('antigravity.apiService.title')}</h2>
          <button type="button" className="modal-close" aria-label={t('common.close')} onClick={onClose}>
            <X size={20} />
          </button>
        </div>
        <div className="modal-body">
          <p>{t('antigravity.apiService.description')}</p>
          {state && !state.baseUrl && (
            <p>{t(state.requiresLocalhost
              ? 'antigravity.apiService.localhostRequired'
              : 'antigravity.apiService.gatewayRequired')}</p>
          )}
          {baseUrl && (
            <>
              <div className="flex flex-wrap items-center gap-2">
                <span>Base URL</span>
                <code>{baseUrl}</code>
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => void copy(baseUrl)}>
                  {t('antigravity.apiService.copyUrl')}
                </button>
              </div>
              {state?.modelIds.length === 0 ? <p>{t('antigravity.apiService.noModels')}</p> : (
                <p>{t('antigravity.apiService.exampleModel')} <code>{state?.modelIds[0]}</code></p>
              )}
            </>
          )}
          {apiKey && (
            <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => void copy(apiKey)}>
              {t('antigravity.apiService.copyKey')}
            </button>
          )}
          {busy && <p role="status">{t('common.loading')}</p>}
          {notice && <p role={notice === 'copied' ? 'status' : 'alert'}>{t(`antigravity.apiService.${notice}`)}</p>}
          {confirmRevoke && (
            <p role="status">{t('antigravity.apiService.revokeNotice')}</p>
          )}
        </div>
        <div className="modal-footer">
          <button type="button" className="btn btn-secondary" onClick={onOpenGateway}>{t('antigravity.apiService.openGateway')}</button>
          {!state && !busy && (
            <button type="button" className="btn btn-secondary" onClick={() => void change('status')}>{t('antigravity.apiService.retry')}</button>
          )}
          {state?.baseUrl && !state.configured && (
            <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void change('create')}>
              {t('antigravity.apiService.create')}
            </button>
          )}
          {state?.configured && (!confirmRevoke ? (
            <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => setConfirmRevoke(true)}>
              {t('antigravity.apiService.revoke')}
            </button>
          ) : (
            <>
              <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => setConfirmRevoke(false)}>
                {t('common.cancel')}
              </button>
              <button type="button" className="btn btn-danger" disabled={busy} onClick={() => void change('revoke')}>
                {t('antigravity.apiService.confirmRevoke')}
              </button>
            </>
          ))}
        </div>
      </div>
    </div>
  );
}
