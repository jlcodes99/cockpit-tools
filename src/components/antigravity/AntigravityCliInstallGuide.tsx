import { useEffect, useRef, useState } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import {
  Check,
  CircleAlert,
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
import { OperationErrorDialog } from '../DiagnosticDialog';
import { useModalErrorState } from '../ModalErrorMessage';
import { PlatformLaunchPathField } from '../PlatformLaunchPathField';
import './AntigravityCliInstallGuide.css';

const BANNER_DISMISSED_STORAGE_KEY = 'cockpit.antigravity.agyGuideDismissed';
const INITIAL_PROBE_DELAY_MS = 160;

const SNOOZE_MS = 24 * 60 * 60 * 1000;

function readReminderTime(): number {
  try {
    const deadline = Number(localStorage.getItem(BANNER_DISMISSED_STORAGE_KEY));
    return Number.isFinite(deadline) && deadline > Date.now() ? deadline : 0;
  } catch {
    return 0;
  }
}

function saveReminderTime(deadline: number) {
  try {
    if (deadline) localStorage.setItem(BANNER_DISMISSED_STORAGE_KEY, String(deadline));
    else localStorage.removeItem(BANNER_DISMISSED_STORAGE_KEY);
  } catch {
    // The mounted banner still honors the delay if storage is unavailable.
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

/** Only the mounted request that started or joined this job may resume. */
export function AntigravityCliUpgradeAction({ onReady, setup }: {
  onReady: () => void;
  setup?: { outdated: boolean; onConfigure: () => void };
}) {
  const { t } = useTranslation();
  const { status, busy, cancelling, start, cancel } = useAntigravityCliInstallState();
  const [failure, setFailure] = useState('');
  const resume = useRef<string | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  useEffect(() => {
    if (!resume.current || busy || !status) return;
    if (status.jobId === resume.current && status.phase === 'failed' && status.error) {
      setFailure(status.error);
    }
    if (status.jobId !== resume.current || status.phase === 'failed' || status.phase === 'cancelled') {
      resume.current = null;
    } else if (status.phase === 'installed' && status.unifiedReady) {
      resume.current = null;
      onReady();
    }
  }, [status, busy, onReady]);

  const handleClick = async () => {
    setFailure('');
    try {
      if (busy) {
        resume.current = null;
        await cancel();
      } else if (status?.unifiedReady) {
        onReady();
      } else {
        const next = await start();
        if (!mounted.current) return;
        if (next?.unifiedReady && next.phase === 'installed') onReady();
        else if (next?.phase === 'failed' && next.error) setFailure(next.error);
        else if (next?.jobId && isAntigravityCliInstallBusy(next.phase)) resume.current = next.jobId;
      }
    } catch (error) {
      resume.current = null;
      setFailure(String(error));
    }
  };
  const percent = resolveProgressPercent(status);
  const feedback = busy && status && <span role="status">{resolvePhaseLabel(status, t)} {percent !== null && `${percent}%`}</span>;
  const failureDialog = failure && (
    <OperationErrorDialog message={resolveAntigravityCliInstallError(failure, t)} onClose={() => setFailure('')} />
  );
  const action = (
    <button type="button" className="btn btn-primary btn-sm" disabled={!status?.supported || cancelling}
      onClick={() => void handleClick()}>
      {busy ? t('common.cancel') : status?.unifiedReady ? t('common.retry')
        : status?.installedVersion || setup?.outdated ? t('accounts.agyQuota.install.upgradeAction') : t('accounts.agyQuota.install.installAction')}
    </button>
  );
  if (!setup) return <div className="antigravity-cli-upgrade-action">{feedback}{action}{failureDialog}</div>;

  const title = status?.installedVersion
    ? t(status.unifiedReady ? 'accounts.agyQuota.install.statusReady' : 'accounts.agyQuota.install.statusOutdated', {
        version: status.installedVersion,
      })
    : t(setup.outdated ? 'accounts.agyQuota.cliOutdated' : 'accounts.agyQuota.cliRequired');
  const requirement = status?.unifiedMinimumVersion
    ? t('accounts.agyQuota.install.bannerDesc', { version: status.unifiedMinimumVersion })
    : t(setup.outdated ? 'accounts.oauth.unifiedCliOutdated' : 'accounts.oauth.unifiedCliRequired');
  return (
    <div className="antigravity-cli-setup-notice">
      {failureDialog}
      <div className="antigravity-cli-setup-message">
        <CircleAlert size={16} aria-hidden="true" />
        <div role={feedback ? undefined : 'alert'}>
          <strong>{title}</strong>
          {feedback || <span>{requirement}</span>}
        </div>
      </div>
      <div className="antigravity-cli-setup-actions">
        {action}
        <button type="button" className="btn btn-ghost btn-sm" onClick={setup.onConfigure}>
          {t('accounts.agyQuota.install.configureAction')}
        </button>
      </div>
    </div>
  );
}

export function AntigravityCliGuideBanner({
  onOpenModal,
}: {
  onOpenModal: () => void;
}) {
  const { t } = useTranslation();
  const { status, busy, start } = useAntigravityCliInstallState(true);
  const [remindAt, setRemindAt] = useState(readReminderTime);

  useEffect(() => {
    if (!remindAt) return;
    if (status?.unifiedReady) {
      saveReminderTime(0);
      setRemindAt(0);
      return;
    }
    const timer = setTimeout(() => setRemindAt(0), Math.max(0, remindAt - Date.now()));
    return () => clearTimeout(timer);
  }, [remindAt, status?.unifiedReady]);

  if (!status || (!busy && (status.unifiedReady || remindAt > Date.now() ||
    (status.state === 'probe_failed' && status.phase !== 'failed')))) return null;

  const isOutdated = Boolean(status.installedVersion) && !status.unifiedReady;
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
                    minimum: status.unifiedMinimumVersion,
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
              : t('accounts.agyQuota.install.bannerDesc', { version: status.unifiedMinimumVersion })}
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
              const deadline = Date.now() + SNOOZE_MS;
              saveReminderTime(deadline);
              setRemindAt(deadline);
            }}
          >
            {t('accounts.agyQuota.install.dismissAction')}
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
    } else if (busy || status?.unifiedReady || status?.phase === 'cancelled') {
      modalError.clear();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status?.phase, status?.error, status?.unifiedReady, busy, t]);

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
  const isOutdated = Boolean(status?.installedVersion) && !status?.unifiedReady;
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
          <OperationErrorDialog message={modalError.message} onClose={modalError.clear} />

          <div className="antigravity-cli-install-summary">
            <div className="antigravity-cli-install-summary-item">
              <span className="antigravity-cli-install-summary-label">
                {t('accounts.agyQuota.install.statusLabel')}
              </span>
              <div>
                <span
                  className={`antigravity-cli-guide-status-pill ${
                    status?.unifiedReady
                      ? 'is-ready'
                      : busy
                        ? 'is-busy'
                        : 'is-warning'
                  }`}
                >
                  {!status
                    ? t('common.loading')
                    : status.unifiedReady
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
                {status ? t('accounts.agyQuota.install.versionRequirements', {
                  quota: status.minimumVersion, login: status.unifiedMinimumVersion,
                }) : t('common.loading')}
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
              {status?.supported && !status.unifiedReady && (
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
