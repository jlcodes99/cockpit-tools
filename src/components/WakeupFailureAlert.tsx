import { AntigravityErrorActions } from './antigravity/AntigravityErrorDialog';
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { CircleAlert, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../hooks/useModalScrollLock';
import { codexBackgroundError } from '../utils/codexBackgroundError';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../utils/privacy';
import { listenSafely } from '../utils/tauriEventListener';
import { formatWakeupRuntimeError, getWakeupErrorDisplayText, parseWakeupStructuredError } from '../utils/wakeupRuntimeError';
import './WakeupFailureAlert.css';

interface FailureAlert {
  id: string;
  platform: 'antigravity' | 'codex';
  taskName: string;
  timestamp: number;
  failures: { accountEmail: string | null; model: string | null; error: string | null }[];
}

export function WakeupFailureAlert() {
  const { t, i18n } = useTranslation();
  const [alerts, setAlerts] = useState<FailureAlert[]>([]);
  const dialog = useRef<HTMLDivElement>(null);
  const open = alerts.length > 0;
  const close = () => {
    const visible = new Set(alerts.map(({ id }) => id));
    setAlerts((current) => current.filter(({ id }) => !visible.has(id)));
  };
  useEscCloseTopmost(open, close, dialog);
  useModalFocusTrap(dialog, open);
  useModalScrollLock(open);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const drain = async () => {
      if (disposed) return;
      try {
        const pending = await invoke<FailureAlert[]>('wakeup_take_failure_alerts');
        if (!disposed && pending.length) {
          setAlerts((current) => [...current, ...pending]);
        }
      } catch (error) {
        console.warn('[WakeupFailureAlert] Unable to read pending alerts:', error);
      }
    };
    void listenSafely('wakeup://failure-alerts-available', () => { void drain(); }).then((stop) => {
      if (disposed) {
        stop();
        return;
      }
      unlisten = stop;
      void drain();
    }).catch((error) => {
      console.warn('[WakeupFailureAlert] Unable to subscribe to wakeup failures:', error);
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  if (!open) return null;
  const privacyMode = isPrivacyModeEnabledByDefault();

  return createPortal(
    <div className="modal-overlay wakeup-failure-overlay">
      <div ref={dialog} tabIndex={-1} className="modal wakeup-failure-dialog" role="alertdialog"
        aria-modal="true" aria-labelledby="wakeup-failure-title">
        <div className="modal-header wakeup-failure-header">
          <span className="wakeup-failure-icon"><CircleAlert size={22} aria-hidden="true" /></span>
          <h2 id="wakeup-failure-title">{t('wakeup.failureAlert.title')}</h2>
          <button type="button" className="modal-close" aria-label={t('common.close')} onClick={close}>
            <X aria-hidden="true" />
          </button>
        </div>
        <div className="modal-body wakeup-failure-body">
          {alerts.map(({ id, taskName, platform, timestamp, failures }) => (
            <section className="wakeup-failure-run" key={id}>
              <div className="wakeup-failure-meta">
                <span className="wakeup-failure-platform">{t(platform === 'codex' ? 'nav.codex' : 'nav.overview')}</span>
                <time dateTime={new Date(timestamp).toISOString()}>{new Date(timestamp).toLocaleString(i18n.language)}</time>
              </div>
              <h3 className="wakeup-failure-task" title={taskName}>{taskName}</h3>
              <ul className="wakeup-failure-list">
                {failures.map(({ accountEmail, model, error }, index) => {
                  const account = maskSensitiveValue(accountEmail, privacyMode);
                  const detail = platform !== 'codex' && parseWakeupStructuredError(error);
                  let reason = error && (platform === 'codex'
                    ? (error === 'CODEX_WAKEUP_POOL_EMPTY' ? t('codex.wakeup.taskAccountsApiPoolEmpty') : codexBackgroundError(error, t))
                    : formatWakeupRuntimeError(getWakeupErrorDisplayText(error), t));
                  if (reason && accountEmail && privacyMode) reason = reason.split(accountEmail).join(account);
                  return (
                    <li className="wakeup-failure-item" key={index}>
                      <p className="wakeup-failure-reason">{reason || t('common.unknown')}</p>
                      {(account || model) && <div className="wakeup-failure-target">
                        {account && <span title={account}>{account}</span>}
                        {model && <span title={model}>{model}</span>}
                      </div>}
                      {detail && <AntigravityErrorActions message={reason || undefined}
                        validationUrl={detail.validationUrl} appealUrl={detail.appealUrl} />}
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </div>
        <div className="modal-footer wakeup-failure-footer">
          <button type="button" className="btn btn-primary" onClick={close}>{t('common.gotIt')}</button>
        </div>
      </div>
    </div>, document.body,
  );
}
