import { useEffect, useState } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import {
  Check,
  Copy,
  Download,
  ExternalLink,
  RefreshCw,
  Settings2,
  Terminal,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  cancelAntigravityCliInstall,
  fetchAntigravityCliInstallStatus,
  formatInstallBytes,
  getCachedAntigravityCliInstallStatus,
  isAntigravityCliInstallBusy,
  resolveAntigravityCliInstallError,
  startAntigravityCliInstall,
  subscribeAntigravityCliInstallStatus,
  type AntigravityCliInstallStatus,
} from '../../services/antigravityCliInstallService';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { PlatformLaunchPathField } from '../PlatformLaunchPathField';
import './AntigravityCliInstallGuide.css';

const BANNER_DISMISSED_STORAGE_KEY = 'cockpit.antigravity.agyGuideDismissed';
const INITIAL_PROBE_DELAY_MS = 160;

function readBannerDismissed(): boolean {
  try {
    return typeof sessionStorage !== 'undefined' && sessionStorage.getItem(BANNER_DISMISSED_STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

function writeBannerDismissed(dismissed: boolean) {
  try {
    if (typeof sessionStorage === 'undefined') return;
    if (dismissed) sessionStorage.setItem(BANNER_DISMISSED_STORAGE_KEY, '1');
    else sessionStorage.removeItem(BANNER_DISMISSED_STORAGE_KEY);
  } catch {
    // Ignore restricted sessionStorage environments.
  }
}

function resolvePhaseLabel(status: AntigravityCliInstallStatus, t: ReturnType<typeof useTranslation>['t']): string {
  switch (status.phase) {
    case 'checking':
      return t('accounts.agyQuota.install.phaseChecking');
    case 'downloading':
      return status.targetVersion
        ? t('accounts.agyQuota.install.phaseDownloadingVersion', { version: status.targetVersion })
        : t('accounts.agyQuota.install.phaseDownloading');
    case 'verifying':
      return t('accounts.agyQuota.install.phaseVerifying');
    case 'installing':
      return t('accounts.agyQuota.install.phaseInstalling');
    default:
      return '';
  }
}

function resolveProgressPercent(status: AntigravityCliInstallStatus | null): number | null {
  if (!status || status.phase !== 'downloading') return null;
  if (!status.totalBytes || status.totalBytes <= 0) return null;
  return Math.max(2, Math.min(100, Math.round((status.receivedBytes / status.totalBytes) * 100)));
}

export function useAntigravityCliInstallState(deferInitialProbe = false) {
  const [status, setStatus] = useState<AntigravityCliInstallStatus | null>(() =>
    getCachedAntigravityCliInstallStatus(),
  );
  const [starting, setStarting] = useState(false);
  const [cancelling, setCancelling] = useState(false);

  useEffect(() => {
    let disposed = false;
    const unsubscribe = subscribeAntigravityCliInstallStatus((next) => {
      if (!disposed) setStatus(next);
    });

    const triggerInitial = () => {
      void fetchAntigravityCliInstallStatus(false)
        .then((next) => {
          if (!disposed) setStatus(next);
        })
        .catch(() => undefined);
    };

    if (deferInitialProbe && !getCachedAntigravityCliInstallStatus()) {
      const timer = setTimeout(triggerInitial, INITIAL_PROBE_DELAY_MS);
      return () => {
        disposed = true;
        clearTimeout(timer);
        unsubscribe();
      };
    }

    triggerInitial();
    return () => {
      disposed = true;
      unsubscribe();
    };
  }, [deferInitialProbe]);

  const busy = starting || isAntigravityCliInstallBusy(status?.phase);

  const start = async () => {
    if (busy) return status;
    setStarting(true);
    try {
      const next = await startAntigravityCliInstall();
      setStatus(next);
      return next;
    } finally {
      setStarting(false);
    }
  };

  const cancel = async () => {
    if (cancelling) return status;
    setCancelling(true);
    try {
      const next = await cancelAntigravityCliInstall();
      setStatus(next);
      return next;
    } finally {
      setCancelling(false);
    }
  };

  const recheck = async () => {
    const next = await fetchAntigravityCliInstallStatus(true);
    setStatus(next);
    return next;
  };

  return {
    status,
    busy,
    cancelling,
    start,
    cancel,
    recheck,
  };
}

export function AntigravityCliGuideBanner({
  onOpenModal,
}: {
  onOpenModal: () => void;
}) {
  const { t } = useTranslation();
  const { status, busy, start } = useAntigravityCliInstallState(true);
  const [dismissed, setDismissed] = useState<boolean>(() => readBannerDismissed());

  useEffect(() => {
    if (status?.ready) {
      writeBannerDismissed(false);
      setDismissed(false);
    }
  }, [status?.ready]);

  if (!status) return null;
  if (status.ready && !busy) return null;
  if (dismissed && !busy) return null;

  const isOutdated = status.state === 'outdated';
  const percent = resolveProgressPercent(status);
  const phaseLabel = resolvePhaseLabel(status, t);

  const handleQuickInstall = async () => {
    try {
      const next = await start();
      if (next?.phase === 'failed') {
        onOpenModal();
      }
    } catch {
      onOpenModal();
    }
  };

  // If a background install started from the banner fails, surface it cleanly in the modal
  // when the user clicks details/retry instead of leaving a dead button.
  const failedInBanner = status.phase === 'failed' && Boolean(status.error);

  return (
    <section className="antigravity-cli-guide-banner" aria-live="polite">
      <div className="antigravity-cli-guide-banner-main">
        <span className="antigravity-cli-guide-banner-icon" aria-hidden="true">
          <Terminal size={16} />
        </span>
        <div className="antigravity-cli-guide-banner-body">
          <div className="antigravity-cli-guide-banner-title-row">
            <span className="antigravity-cli-guide-banner-title">
              {isOutdated
                ? t('accounts.agyQuota.install.bannerOutdatedTitle', {
                    current: status.installedVersion ?? '-',
                    minimum: status.minimumVersion,
                  })
                : t('accounts.agyQuota.install.bannerMissingTitle')}
            </span>
            <span
              className={`antigravity-cli-guide-status-pill ${
                busy ? 'is-busy' : 'is-warning'
              }`}
            >
              {busy
                ? phaseLabel || t('accounts.agyQuota.install.installingShort')
                : isOutdated
                  ? t('accounts.agyQuota.cliOutdated')
                  : t('accounts.agyQuota.cliRequired')}
            </span>
          </div>
          <p className="antigravity-cli-guide-banner-desc">
            {failedInBanner
              ? resolveAntigravityCliInstallError(status.error, t)
              : t('accounts.agyQuota.install.bannerDesc')}
          </p>
          {busy && (
            <div className="antigravity-cli-guide-banner-progress">
              <div className="antigravity-cli-guide-progress-track">
                <div
                  className={`antigravity-cli-guide-progress-fill${
                    percent === null ? ' is-indeterminate' : ''
                  }`}
                  style={percent !== null ? { width: `${percent}%` } : undefined}
                />
              </div>
              <span className="antigravity-cli-guide-progress-meta">
                {percent !== null
                  ? `${percent}% (${formatInstallBytes(status.receivedBytes)} / ${formatInstallBytes(status.totalBytes ?? 0)})`
                  : status.receivedBytes > 0
                    ? formatInstallBytes(status.receivedBytes)
                    : phaseLabel}
              </span>
            </div>
          )}
        </div>
      </div>

      <div className="antigravity-cli-guide-banner-actions">
        {status.supported && (
          <button
            type="button"
            className="btn btn-primary btn-sm"
            disabled={busy}
            onClick={() => void handleQuickInstall()}
          >
            {busy ? (
              <div className="loading-spinner small" />
            ) : (
              <Download size={14} aria-hidden="true" />
            )}
            <span>
              {busy
                ? t('accounts.agyQuota.install.installingShort')
                : isOutdated
                  ? t('accounts.agyQuota.install.upgradeAction')
                  : t('accounts.agyQuota.install.installAction')}
            </span>
          </button>
        )}
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          onClick={onOpenModal}
        >
          <Settings2 size={14} aria-hidden="true" />
          <span>{t('accounts.agyQuota.install.configureAction')}</span>
        </button>
        {!busy && (
          <button
            type="button"
            className="btn btn-ghost btn-sm antigravity-cli-guide-dismiss"
            title={t('accounts.agyQuota.install.dismissAction')}
            aria-label={t('accounts.agyQuota.install.dismissAction')}
            onClick={() => {
              writeBannerDismissed(true);
              setDismissed(true);
            }}
          >
            <X size={15} />
          </button>
        )}
      </div>
    </section>
  );
}

export function AntigravityCliInstallModal({
  onClose,
  onRefreshAllQuota,
  refreshingAllQuota,
}: {
  onClose: () => void;
  onRefreshAllQuota?: () => void;
  refreshingAllQuota?: boolean;
}) {
  const { t } = useTranslation();
  const { status, busy, cancelling, start, cancel, recheck } = useAntigravityCliInstallState(false);
  const [pathSaving, setPathSaving] = useState(false);
  const [commandCopied, setCommandCopied] = useState(false);
  const modalError = useModalErrorState();

  useEffect(() => {
    if (typeof window === 'undefined') return undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !pathSaving) {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onClose, pathSaving]);

  useEffect(() => {
    if (status?.phase === 'failed' && status.error) {
      modalError.report(resolveAntigravityCliInstallError(status.error, t));
    } else if (busy || status?.ready || status?.phase === 'cancelled') {
      modalError.clear();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status?.phase, status?.error, status?.ready, busy, t]);

  const handleInstallClick = async () => {
    modalError.clear();
    try {
      await start();
    } catch (cause) {
      modalError.report(resolveAntigravityCliInstallError(String(cause), t));
    }
  };

  const handleCancelInstall = async () => {
    modalError.clear();
    try {
      await cancel();
    } catch (cause) {
      modalError.report(resolveAntigravityCliInstallError(String(cause), t));
    }
  };

  const handleOpenGuide = async () => {
    if (!status?.guideUrl) return;
    try {
      await openUrl(status.guideUrl);
    } catch (cause) {
      modalError.report(
        t('messages.actionFailed', {
          action: t('appPath.missing.installationGuide'),
          error: String(cause),
        }),
      );
    }
  };

  const handleCopyCommand = async () => {
    if (!status?.installCommand) return;
    try {
      await writeText(status.installCommand);
      setCommandCopied(true);
      setTimeout(() => setCommandCopied(false), 1800);
    } catch {
      modalError.report(t('common.shared.export.copyFailed'));
    }
  };

  const percent = resolveProgressPercent(status);
  const phaseLabel = status ? resolvePhaseLabel(status, t) : '';
  const isOutdated = status?.state === 'outdated';
  const effectivePath = status?.resolvedPath || status?.defaultInstallPath || '-';

  return (
    <div className="modal-overlay">
      <div
        className="modal antigravity-cli-install-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="antigravity-cli-install-modal-title"
      >
        <div className="modal-header">
          <div className="antigravity-cli-install-heading">
            <span className="antigravity-cli-guide-banner-icon" aria-hidden="true">
              <Terminal size={16} />
            </span>
            <h2 id="antigravity-cli-install-modal-title">
              {t('accounts.agyQuota.install.modalTitle')}
            </h2>
          </div>
          <button
            type="button"
            className="modal-close"
            disabled={pathSaving}
            onClick={onClose}
            aria-label={t('common.close')}
          >
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">
          <ModalErrorMessage message={modalError.message} scrollKey={modalError.scrollKey} />

          <div className="antigravity-cli-install-summary">
            <div className="antigravity-cli-install-summary-item">
              <span className="antigravity-cli-install-summary-label">
                {t('accounts.agyQuota.install.statusLabel')}
              </span>
              <div>
                <span
                  className={`antigravity-cli-guide-status-pill ${
                    status?.ready
                      ? 'is-ready'
                      : busy
                        ? 'is-busy'
                        : 'is-warning'
                  }`}
                >
                  {!status
                    ? t('common.loading')
                    : status.ready
                      ? t('accounts.agyQuota.install.statusReady', {
                          version: status.installedVersion ?? status.minimumVersion,
                        })
                      : busy
                        ? phaseLabel || t('accounts.agyQuota.install.installingShort')
                        : isOutdated
                          ? t('accounts.agyQuota.install.statusOutdated', {
                              version: status.installedVersion ?? '-',
                            })
                          : t('accounts.agyQuota.cliRequired')}
                </span>
              </div>
            </div>

            <div className="antigravity-cli-install-summary-item">
              <span className="antigravity-cli-install-summary-label">
                {t('accounts.agyQuota.install.minimumVersionLabel')}
              </span>
              <span className="antigravity-cli-install-summary-value is-mono">
                v{status?.minimumVersion ?? '1.5.22'}+
              </span>
            </div>

            <div className="antigravity-cli-install-summary-item is-wide">
              <span className="antigravity-cli-install-summary-label">
                {status?.resolvedPath
                  ? t('accounts.agyQuota.install.currentPathLabel')
                  : t('accounts.agyQuota.install.defaultPathLabel')}
              </span>
              <span
                className="antigravity-cli-install-summary-value is-mono"
                title={effectivePath}
              >
                {effectivePath}
              </span>
            </div>
          </div>

          <section className="antigravity-cli-install-section">
            <div className="antigravity-cli-install-section-header">
              <h3 className="antigravity-cli-install-section-title">
                {t('accounts.agyQuota.install.autoSectionTitle')}
              </h3>
            </div>
            <p className="antigravity-cli-install-section-desc">
              {t('accounts.agyQuota.install.autoSectionDesc')}
            </p>

            {busy && status && (
              <div className="antigravity-cli-install-progress-box" role="status">
                <div className="antigravity-cli-install-progress-header">
                  <span>{phaseLabel}</span>
                  <span className="antigravity-cli-guide-progress-meta">
                    {percent !== null
                      ? `${percent}% · ${formatInstallBytes(status.receivedBytes)} / ${formatInstallBytes(status.totalBytes ?? 0)}`
                      : status.receivedBytes > 0
                        ? formatInstallBytes(status.receivedBytes)
                        : ''}
                  </span>
                </div>
                <div className="antigravity-cli-guide-progress-track">
                  <div
                    className={`antigravity-cli-guide-progress-fill${
                      percent === null ? ' is-indeterminate' : ''
                    }`}
                    style={percent !== null ? { width: `${percent}%` } : undefined}
                  />
                </div>
              </div>
            )}

            <div className="antigravity-cli-install-primary-row">
              {status?.supported && !status.ready && (
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={busy || pathSaving}
                  onClick={() => void handleInstallClick()}
                >
                  {busy ? (
                    <div className="loading-spinner small" />
                  ) : (
                    <Download size={15} aria-hidden="true" />
                  )}
                  <span>
                    {busy
                      ? t('accounts.agyQuota.install.installingShort')
                      : isOutdated
                        ? t('accounts.agyQuota.install.upgradeAction')
                        : t('accounts.agyQuota.install.installAction')}
                  </span>
                </button>
              )}

              {busy && (
                <button
                  type="button"
                  className="btn btn-secondary"
                  disabled={cancelling}
                  onClick={() => void handleCancelInstall()}
                >
                  <span>{t('common.cancel')}</span>
                </button>
              )}

              {!busy && (
                <button
                  type="button"
                  className="btn btn-secondary"
                  disabled={pathSaving}
                  onClick={() => {
                    modalError.clear();
                    void recheck();
                  }}
                >
                  <RefreshCw size={14} aria-hidden="true" />
                  <span>{t('accounts.agyQuota.install.recheckAction')}</span>
                </button>
              )}
            </div>

            {status && (
              <div className="antigravity-cli-install-links">
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => void handleOpenGuide()}
                >
                  <ExternalLink size={13} aria-hidden="true" />
                  <span>{t('appPath.missing.installationGuide')}</span>
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => void handleCopyCommand()}
                >
                  {commandCopied ? (
                    <Check size={13} aria-hidden="true" />
                  ) : (
                    <Copy size={13} aria-hidden="true" />
                  )}
                  <span>
                    {t(
                      commandCopied
                        ? 'common.copied'
                        : 'appPath.missing.copyInstallCommand',
                    )}
                  </span>
                </button>
              </div>
            )}
          </section>

          <section className="antigravity-cli-install-section">
            <h3 className="antigravity-cli-install-section-title">
              {t('accounts.agyQuota.install.manualSectionTitle')}
            </h3>
            <p className="antigravity-cli-install-section-desc">
              {t('accounts.agyQuota.install.manualSectionDesc')}
            </p>
            <PlatformLaunchPathField
              target="antigravity_cli"
              disabled={busy}
              onSaving={setPathSaving}
              onSaved={() => {
                modalError.clear();
                void recheck();
              }}
            />
          </section>
        </div>

        <div className="modal-footer">
          <button
            type="button"
            className="btn btn-secondary"
            disabled={pathSaving}
            onClick={onClose}
          >
            {t('common.close')}
          </button>
          {status?.ready && onRefreshAllQuota && (
            <button
              type="button"
              className="btn btn-primary"
              disabled={Boolean(refreshingAllQuota) || pathSaving}
              onClick={() => {
                onClose();
                onRefreshAllQuota();
              }}
            >
              <RefreshCw size={14} aria-hidden="true" />
              <span>{t('accounts.agyQuota.install.refreshQuotaNow')}</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
