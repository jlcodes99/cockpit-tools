import { openUrl } from '@tauri-apps/plugin-opener';
import {
  Check,
  ChevronLeft,
  CircleAlert,
  Copy,
  Globe,
  KeyRound,
  Monitor,
  RefreshCw,
  X,
} from 'lucide-react';
import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { getGeminiAccountIdentity } from '../../presentation/geminiAccountPresentation';
import * as service from '../../services/geminiDesktopService';
import { useGeminiAccountStore } from '../../stores/useGeminiAccountStore';
import type {
  GeminiDesktopAccount,
  GeminiOAuthStartResponse,
  GeminiWindowsLoginStartResponse,
} from '../../types/geminiDesktop';
import { MfaQuickCodeSelect } from '../MfaQuickCodeSelect';
import { ModalErrorMessage } from '../ModalErrorMessage';

interface Props {
  target?: GeminiDesktopAccount;
  mask: (value: string) => string;
  onClose: () => void;
}

function extractErrorCode(cause: unknown): string {
  const raw = cause instanceof Error ? cause.message : String(cause ?? '');
  return raw.split(':')[0]?.trim() ?? '';
}

export function GeminiAddAccountModal({ target, mask, onClose }: Props) {
  const { t } = useTranslation();
  const titleId = useId();
  const fieldId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);

  const clientInfo = useGeminiAccountStore((state) => state.clientInfo);
  const clientLoading = useGeminiAccountStore((state) => state.clientLoading);
  const fetchClientInfo = useGeminiAccountStore((state) => state.fetchClientInfo);
  const accountsChanged = useGeminiAccountStore((state) => state.accountsChanged);

  const isWindowsClientAuth = clientInfo?.auth_flow === 'windows_client';

  const [oauth, setOAuth] = useState<GeminiOAuthStartResponse | null>(null);
  const [oauthPreparing, setOAuthPreparing] = useState(false);
  const [oauthPrepareError, setOAuthPrepareError] = useState<string | null>(null);
  const [waiting, setWaiting] = useState(false);
  const [callback, setCallback] = useState('');
  const [callbackSubmitting, setCallbackSubmitting] = useState(false);
  const [callbackError, setCallbackError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const [winSession, setWinSession] = useState<GeminiWindowsLoginStartResponse | null>(null);
  const [winStarting, setWinStarting] = useState(false);

  const [error, setError] = useState<string | null>(null);
  const [errorScrollKey, setErrorScrollKey] = useState(0);
  const [success, setSuccess] = useState<string | null>(null);

  const attempt = useRef(0);
  const oauthLoginId = useRef<string | null>(null);
  const winLoginId = useRef<string | null>(null);
  const mounted = useRef(false);
  const closeTimer = useRef<number | null>(null);

  const reportError = useCallback((message: string) => {
    setError(message);
    setErrorScrollKey((prev) => prev + 1);
  }, []);

  const resolveAuthErrorMessage = useCallback((cause: unknown, fallbackKey: string) => {
    const code = extractErrorCode(cause);
    switch (code) {
      case 'GEMINI_DESKTOP_NOT_FOUND':
        return t('appPath.missing.noInstallation', { app: t('nav.gemini') });
      case 'GEMINI_WINDOWS_LOGIN_WINDOW_CLOSED':
        return t('geminiDesktop.windowsLoginWindowClosed');
      case 'GEMINI_OAUTH_ACCOUNT_MISMATCH':
        return t('geminiDesktop.oauthAccountMismatch');
      case 'GEMINI_OAUTH_IDENTITY_ALREADY_EXISTS':
        return t('geminiDesktop.oauthIdentityExists');
      default:
        return t(fallbackKey);
    }
  }, [t]);

  const cancelActiveSessions = useCallback(() => {
    attempt.current += 1;
    const activeOAuth = oauthLoginId.current;
    oauthLoginId.current = null;
    const activeWin = winLoginId.current;
    winLoginId.current = null;
    setOAuth(null);
    setOAuthPreparing(false);
    setWinSession(null);
    setWinStarting(false);
    setWaiting(false);
    setCallback('');
    setCallbackError(null);
    if (activeOAuth) {
      void service.cancelGeminiDesktopOAuth(activeOAuth).catch(() => {});
    }
    if (activeWin) {
      void service.cancelGeminiDesktopWindowsLogin(activeWin).catch(() => {});
    }
  }, []);

  const close = useCallback(() => {
    if (closeTimer.current !== null) {
      window.clearTimeout(closeTimer.current);
      closeTimer.current = null;
    }
    cancelActiveSessions();
    onClose();
  }, [cancelActiveSessions, onClose]);

  useModalScrollLock(true);
  useModalFocusTrap(dialogRef, true);
  useEscCloseTopmost(!winStarting, close, dialogRef);

  const scheduleAutoClose = useCallback(() => {
    if (closeTimer.current !== null) {
      window.clearTimeout(closeTimer.current);
    }
    closeTimer.current = window.setTimeout(() => {
      if (mounted.current) onClose();
    }, 900);
  }, [onClose]);

  const waitForOAuthCallback = useCallback(async (session: GeminiOAuthStartResponse, revision: number) => {
    setWaiting(true);
    try {
      while (attempt.current === revision) {
        try {
          await service.completeGeminiDesktopOAuth(session.login_id);
        } catch (cause) {
          const code = extractErrorCode(cause);
          if (
            (code === 'GEMINI_OAUTH_CALLBACK_PENDING' || code === 'GEMINI_OAUTH_EXCHANGE_IN_PROGRESS')
            && Date.now() < session.expires_at * 1000
          ) {
            await new Promise<void>((resolve) => window.setTimeout(resolve, 1000));
            continue;
          }
          throw cause;
        }
        if (oauthLoginId.current === session.login_id) oauthLoginId.current = null;
        void accountsChanged('oauth');
        if (attempt.current !== revision || !mounted.current) return;
        setOAuth(null);
        setCallback('');
        setCallbackError(null);
        setError(null);
        setSuccess(t('accounts.oauth.success'));
        scheduleAutoClose();
        return;
      }
    } catch (cause) {
      if (attempt.current === revision && mounted.current) {
        setOAuthPrepareError(resolveAuthErrorMessage(cause, 'geminiDesktop.oauthCompleteFailed'));
        setOAuth(null);
        oauthLoginId.current = null;
        void service.cancelGeminiDesktopOAuth(session.login_id).catch(() => {});
      }
    } finally {
      if (attempt.current === revision && mounted.current) setWaiting(false);
    }
  }, [accountsChanged, resolveAuthErrorMessage, scheduleAutoClose, t]);

  const prepareOAuth = useCallback(async () => {
    cancelActiveSessions();
    const revision = attempt.current;
    setOAuthPreparing(true);
    setOAuthPrepareError(null);
    setError(null);
    setSuccess(null);
    setCopied(false);
    try {
      const session = await service.startGeminiDesktopOAuth(target?.id, target?.email || undefined);
      if (attempt.current !== revision || !mounted.current) {
        void service.cancelGeminiDesktopOAuth(session.login_id).catch(() => {});
        return;
      }
      oauthLoginId.current = session.login_id;
      setOAuth(session);
      setOAuthPreparing(false);
      void waitForOAuthCallback(session, revision);
    } catch {
      if (attempt.current === revision && mounted.current) {
        setOAuthPreparing(false);
        setOAuthPrepareError(t('geminiDesktop.oauthStartFailed'));
      }
    }
  }, [cancelActiveSessions, t, target?.email, target?.id, waitForOAuthCallback]);

  const waitForWindowsLogin = useCallback(async (session: GeminiWindowsLoginStartResponse, revision: number) => {
    setWaiting(true);
    try {
      while (attempt.current === revision) {
        try {
          await service.completeGeminiDesktopWindowsLogin(session.login_id);
        } catch (cause) {
          const code = extractErrorCode(cause);
          if (
            (code === 'GEMINI_OAUTH_CALLBACK_PENDING' || code === 'GEMINI_OAUTH_EXCHANGE_IN_PROGRESS')
            && Date.now() < session.expires_at * 1000
          ) {
            await new Promise<void>((resolve) => window.setTimeout(resolve, 1000));
            continue;
          }
          throw cause;
        }
        if (winLoginId.current === session.login_id) winLoginId.current = null;
        await accountsChanged('oauth');
        if (attempt.current !== revision || !mounted.current) return;
        setWinSession(null);
        setError(null);
        setSuccess(t('accounts.oauth.success'));
        scheduleAutoClose();
        return;
      }
    } catch (cause) {
      if (attempt.current === revision && mounted.current) {
        winLoginId.current = null;
        setWinSession(null);
        reportError(resolveAuthErrorMessage(cause, 'geminiDesktop.oauthCompleteFailed'));
      }
    } finally {
      if (attempt.current === revision && mounted.current) setWaiting(false);
    }
  }, [accountsChanged, reportError, resolveAuthErrorMessage, scheduleAutoClose, t]);

  const handleStartWindowsLogin = async () => {
    if (winStarting) return;
    cancelActiveSessions();
    const revision = attempt.current;
    setWinStarting(true);
    setError(null);
    setSuccess(null);
    try {
      const session = await service.startGeminiDesktopWindowsLogin(target?.id);
      if (attempt.current !== revision || !mounted.current) {
        void service.cancelGeminiDesktopWindowsLogin(session.login_id).catch(() => {});
        return;
      }
      winLoginId.current = session.login_id;
      setWinSession(session);
      setWinStarting(false);
      void waitForWindowsLogin(session, revision);
    } catch (cause) {
      if (attempt.current === revision && mounted.current) {
        setWinStarting(false);
        reportError(resolveAuthErrorMessage(cause, 'geminiDesktop.oauthStartFailed'));
      }
    }
  };

  useEffect(() => {
    mounted.current = true;
    if (!clientInfo) {
      void fetchClientInfo();
    }
    return () => {
      mounted.current = false;
      if (closeTimer.current !== null) {
        window.clearTimeout(closeTimer.current);
        closeTimer.current = null;
      }
      attempt.current += 1;
      const activeOAuth = oauthLoginId.current;
      oauthLoginId.current = null;
      const activeWin = winLoginId.current;
      winLoginId.current = null;
      if (activeOAuth) void service.cancelGeminiDesktopOAuth(activeOAuth).catch(() => {});
      if (activeWin) void service.cancelGeminiDesktopWindowsLogin(activeWin).catch(() => {});
    };
  }, [clientInfo, fetchClientInfo]);

  useEffect(() => {
    if (!clientInfo) return;
    if (clientInfo.auth_flow !== 'windows_client') {
      void prepareOAuth();
    } else {
      cancelActiveSessions();
    }
  }, [clientInfo, prepareOAuth, cancelActiveSessions]);

  const handleCopyOAuthUrl = async () => {
    if (!oauth?.auth_url) return;
    try {
      await navigator.clipboard.writeText(oauth.auth_url);
      setCopied(true);
      window.setTimeout(() => {
        if (mounted.current) setCopied(false);
      }, 2000);
    } catch {
      reportError(t('common.shared.export.copyFailed'));
    }
  };

  const handleOpenBrowser = async () => {
    if (!oauth?.auth_url) return;
    setError(null);
    try {
      await openUrl(oauth.auth_url);
    } catch {
      reportError(t('geminiDesktop.oauthOpenFailed'));
    }
  };

  const handleSubmitCallback = async (event?: FormEvent) => {
    event?.preventDefault();
    const session = oauth;
    if (!session || !callback.trim() || callbackSubmitting) return;
    setCallbackSubmitting(true);
    setCallbackError(null);
    try {
      await service.submitGeminiDesktopOAuthCallback(session.login_id, callback.trim());
      if (mounted.current) setCallback('');
    } catch {
      if (mounted.current) setCallbackError(t('geminiDesktop.oauthCallbackFailed'));
    } finally {
      if (mounted.current) setCallbackSubmitting(false);
    }
  };

  return createPortal(
    <div className="modal-overlay account-add-modal-overlay">
      <div
        ref={dialogRef}
        className="modal-content ghcp-add-modal platform-account-add-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onClick={(event) => event.stopPropagation()}
      >
        <div className="modal-header">
          <button
            type="button"
            className="btn btn-secondary icon-only"
            onClick={close}
            disabled={winStarting}
            title={t('common.back')}
            aria-label={t('common.back')}
          >
            <ChevronLeft size={14} />
          </button>
          <h2 id={titleId}>{t(target ? 'common.reauthorize' : 'common.shared.addAccount')}</h2>
          <button
            type="button"
            className="modal-close"
            onClick={close}
            disabled={winStarting}
            aria-label={t('common.close')}
          >
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">
          <ModalErrorMessage message={error} scrollKey={errorScrollKey} />
          <MfaQuickCodeSelect />

          <div className="add-section oauth-section">
            {target && (
              <div className="oauth-reauthorization-target">
                <KeyRound size={14} />
                <span>{t('common.reauthorize')}</span>
                <strong>{mask(getGeminiAccountIdentity(target)) || t('common.unknown')}</strong>
              </div>
            )}

            {!clientInfo && clientLoading ? (
              <div className="oauth-loading">
                <RefreshCw size={24} className="loading-spinner" />
                <span>{t('common.loading')}</span>
              </div>
            ) : isWindowsClientAuth ? (
              <>
                <p className="section-desc">{t('geminiDesktop.windowsLoginDesc')}</p>

                {success ? (
                  <div className="add-status success" role="status">
                    <Check size={16} />
                    <span>{success}</span>
                  </div>
                ) : winSession ? (
                  <div className="oauth-url-section">
                    <div className="add-status loading" role="status">
                      <RefreshCw size={16} className="loading-spinner" />
                      <span>{t('geminiDesktop.windowsLoginWaiting')}</span>
                    </div>
                    <p className="oauth-hint">{t('geminiDesktop.windowsLoginHint')}</p>
                    <button
                      type="button"
                      className="btn btn-secondary btn-full"
                      onClick={() => {
                        setError(null);
                        cancelActiveSessions();
                      }}
                    >
                      {t('common.cancel')}
                    </button>
                  </div>
                ) : (
                  <button
                    type="button"
                    className="btn btn-primary btn-full"
                    disabled={winStarting}
                    onClick={() => void handleStartWindowsLogin()}
                  >
                    {winStarting ? (
                      <RefreshCw size={16} className="loading-spinner" />
                    ) : (
                      <Monitor size={16} />
                    )}
                    {t(winStarting ? 'common.processing' : 'geminiDesktop.windowsLoginStart')}
                  </button>
                )}
              </>
            ) : (
              <>
                <p className="section-desc">{t('accounts.oauth.hint')}</p>

                {success ? (
                  <div className="add-status success" role="status">
                    <Check size={16} />
                    <span>{success}</span>
                  </div>
                ) : oauthPrepareError ? (
                  <div className="add-status error" role="alert">
                    <CircleAlert size={16} />
                    <span>{oauthPrepareError}</span>
                    <button
                      type="button"
                      className="btn btn-sm btn-outline"
                      onClick={() => void prepareOAuth()}
                    >
                      {t('common.shared.oauth.retry')}
                    </button>
                  </div>
                ) : oauth && !oauthPreparing ? (
                  <div className="oauth-url-section">
                    <div className="oauth-url-box">
                      <input
                        type="text"
                        value={oauth.auth_url}
                        readOnly
                        aria-label={t('accounts.oauth.linkLabel')}
                      />
                      <button
                        type="button"
                        onClick={() => void handleCopyOAuthUrl()}
                        title={t(copied ? 'common.copied' : 'common.copy')}
                        aria-label={t(copied ? 'common.copied' : 'common.copy')}
                      >
                        {copied ? <Check size={16} /> : <Copy size={16} />}
                      </button>
                    </div>

                    <button
                      type="button"
                      className="btn btn-primary btn-full"
                      onClick={() => void handleOpenBrowser()}
                    >
                      <Globe size={16} />
                      {t('common.shared.oauth.openBrowser')}
                    </button>

                    {waiting && (
                      <div className="add-status loading" role="status">
                        <RefreshCw size={16} className="loading-spinner" />
                        <span>{t('geminiDesktop.oauthWaiting')}</span>
                      </div>
                    )}

                    <form className="oauth-manual-callback" onSubmit={(event) => void handleSubmitCallback(event)}>
                      <label htmlFor={`${fieldId}-callback`}>
                        {t('common.shared.oauth.manualCallbackLabel')}
                      </label>
                      <div className="oauth-url-box">
                        <input
                          id={`${fieldId}-callback`}
                          type="text"
                          value={callback}
                          autoComplete="off"
                          spellCheck={false}
                          onChange={(event) => {
                            setCallback(event.target.value);
                            setCallbackError(null);
                          }}
                          placeholder={t('common.shared.oauth.manualCallbackPlaceholder')}
                        />
                        <button
                          type="submit"
                          disabled={callbackSubmitting || !callback.trim()}
                          title={t('common.confirm')}
                          aria-label={t('common.confirm')}
                        >
                          {callbackSubmitting ? (
                            <RefreshCw size={16} className="loading-spinner" />
                          ) : (
                            <Check size={16} />
                          )}
                        </button>
                      </div>
                      {callbackError && (
                        <div className="add-status error" role="alert">
                          <CircleAlert size={16} />
                          <span>{callbackError}</span>
                        </div>
                      )}
                    </form>

                    <p className="oauth-hint">{t('common.shared.oauth.hint')}</p>
                  </div>
                ) : (
                  <div className="oauth-loading">
                    <RefreshCw size={24} className="loading-spinner" />
                    <span>{t('common.shared.oauth.preparing')}</span>
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
