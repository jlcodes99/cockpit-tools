import { useState, useMemo, useCallback, useEffect } from 'react';
import { X, Download, Sparkles, RefreshCw, Check, XCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import { useEscClose } from '../hooks/useEscClose';
import { prependUpdaterReleaseHighlights } from '../utils/updaterReleaseNotes';
import { debInstallCommand } from '../utils/linuxUpdateProgress';
import type { UpdateActionState } from '../types/updater';
import './UpdateNotification.css';

export interface UpdateInfo {
  latest_version: string;
  current_version: string;
  download_url: string;
  release_notes: string;
  release_notes_zh: string;
}

type UpdateCheckSource = 'auto' | 'manual';
type UpdateCheckStatus = 'has_update' | 'up_to_date' | 'failed';

export interface UpdateCheckResult {
  source: UpdateCheckSource;
  status: UpdateCheckStatus;
  currentVersion?: string;
  latestVersion?: string;
  error?: string;
}

interface UpdateNotificationProps {
  visible?: boolean;
  updateInfo?: UpdateInfo | null;
  checking?: boolean;
  onClose: () => void;
  onRestartUpdate?: () => Promise<void>;
  actionState?: UpdateActionState;
  actionVersion?: string | null;
  actionProgress?: number;
  requiresInstall?: boolean;
  manualDownloadOnly?: boolean;
  debPackagePath?: string;
  actionRetryStatus?: string;
  actionError?: string;
  actionErrorDetails?: string;
  skipError?: string;
  onPrimaryAction?: () => Promise<void> | void;
  onCancelUpdate?: () => Promise<void> | void;
  onSkipUpdate?: () => Promise<void> | void;
}

export const UpdateNotification: React.FC<UpdateNotificationProps> = ({
  updateInfo = null,
  visible = true,
  checking = false,
  onClose,
  onRestartUpdate,
  actionState = 'hidden',
  actionVersion = null,
  actionProgress = 0,
  requiresInstall = true,
  manualDownloadOnly = false,
  debPackagePath,
  actionRetryStatus = '',
  actionError = '',
  actionErrorDetails = '',
  skipError = '',
  onPrimaryAction,
  onCancelUpdate,
  onSkipUpdate,
}) => {
  const { t, i18n } = useTranslation();

  const [showErrorDetails, setShowErrorDetails] = useState(false);
  const [isRestarting, setIsRestarting] = useState(false);
  const [isSkipping, setIsSkipping] = useState(false);

  const handleTriggerUpdate = useCallback(async () => {
    if (!onPrimaryAction) {
      return;
    }
    await onPrimaryAction();
  }, [onPrimaryAction]);

  const handleRestartNow = useCallback(async () => {
    setIsRestarting(true);
    try {
      if (onRestartUpdate) {
        await onRestartUpdate();
      } else {
        await invoke('relaunch_after_update');
      }
    } catch (error) {
      console.error('Failed to relaunch after update:', error);
      setIsRestarting(false);
    }
  }, [onRestartUpdate]);

  const handleRetryDownload = useCallback(() => {
    setShowErrorDetails(false);
    void handleTriggerUpdate();
  }, [handleTriggerUpdate]);

  const handleSkipUpdate = useCallback(async () => {
    if (!onSkipUpdate || isSkipping) {
      return;
    }
    setIsSkipping(true);
    try {
      await onSkipUpdate();
    } finally {
      setIsSkipping(false);
    }
  }, [isSkipping, onSkipUpdate]);

  const handleFallbackDownload = async () => {
    if (updateInfo?.download_url) {
      try {
        await openUrl(updateInfo.download_url);
      } catch {
        window.open(updateInfo.download_url, '_blank');
      }
      onClose();
    }
  };

  // 根据语言选择显示中文还是英文更新日志
  const releaseNotes = useMemo(() => {
    if (!updateInfo) return '';
    const isZh = i18n.language.startsWith('zh');
    const notes = isZh && updateInfo.release_notes_zh
      ? updateInfo.release_notes_zh
      : updateInfo.release_notes;
    return prependUpdaterReleaseHighlights(
      updateInfo.latest_version,
      notes,
      i18n.language,
    );
  }, [updateInfo, i18n.language]);

  // 简单的 Markdown 渲染
  const formattedNotes = useMemo(() => {
    if (!releaseNotes) return null;

    const lines = releaseNotes.split('\n');
    const elements: React.ReactNode[] = [];
    let key = 0;

    for (const line of lines) {
      const trimmed = line.trim();
      if (!trimmed) continue;

      if (trimmed.startsWith('### ')) {
        elements.push(
          <h4 key={key++} className="release-notes-heading">
            {trimmed.slice(4)}
          </h4>
        );
      } else if (trimmed.startsWith('## ')) {
        continue;
      } else if (trimmed.startsWith('- ')) {
        const content = trimmed.slice(2);
        const parts = content.split(/\*\*(.*?)\*\*/g);
        elements.push(
          <li key={key++} className="release-notes-item">
            {parts.map((part, i) =>
              i % 2 === 1 ? <strong key={i}>{part}</strong> : part
            )}
          </li>
        );
      }
    }

    return elements.length > 0 ? (
      <ul className="release-notes-list">{elements}</ul>
    ) : null;
  }, [releaseNotes]);

  const versionMatched = updateInfo ? actionVersion === updateInfo.latest_version : false;
  const isDownloading = Boolean(updateInfo) && actionState === 'downloading' && versionMatched;
  const isAuthorizing = actionState === 'authorizing';
  const isInstalling = actionState === 'installing';
  const isDownloaded = Boolean(updateInfo) && actionState === 'ready' && versionMatched;
  const isInstalledWaitingRestart = isDownloaded && requiresInstall === false;
  const clampedProgress = Math.max(0, Math.min(100, Math.round(actionProgress)));
  const mergedRetryStatus = isAuthorizing ? t('update_notification.authorizing') : actionRetryStatus;
  const [longWait, setLongWait] = useState(false);
  useEffect(() => {
    setLongWait(false);
    if (!isAuthorizing) return;
    // A slow prompt is not proof of failure. Keep observing the current
    // operation, including an installer which may have just gained permission.
    const timer = setTimeout(() => setLongWait(true), 30_000);
    return () => clearTimeout(timer);
  }, [isAuthorizing, actionVersion]);
  const showActionError =
    Boolean(actionError) && !checking && !isDownloading && !isAuthorizing && !isInstalling;
  const showReadyBanner = isDownloaded && !showActionError;
  const manualCommand = versionMatched && (isAuthorizing || showActionError)
    ? debInstallCommand(debPackagePath) : undefined;
  const isError = showActionError && !isInstalledWaitingRestart;
  const showRestartAction = isDownloaded && !isError;
  const canSkipByState = actionState === 'available' || isDownloaded;
  const showSkipAction = Boolean(onSkipUpdate)
    && canSkipByState
    && !checking
    && !isDownloading
    && !isInstalling
    && !showActionError;
  const modalTitle = updateInfo
    ? t('update_notification.title')
    : t('settings.about.checkUpdate');

  const handleClose = () => {
    if (isRestarting || isInstalling) {
      return;
    }
    onClose();
  };
  useEscClose(visible, handleClose);

  if (!updateInfo) {
    const waitingMessage = checking
      ? mergedRetryStatus || t('settings.about.checking')
      : t('common.loading');

    return (
      <div className="modal-overlay update-overlay">
        <div className="modal update-modal" onClick={(event) => event.stopPropagation()}>
          <div className="modal-header">
            <h2 className="update-modal-title">
              <span className="update-icon">
                <Sparkles size={18} />
              </span>
              {modalTitle}
            </h2>
            <button
              className="modal-close"
              onClick={handleClose}
              aria-label={t('common.cancel')}
              disabled={isRestarting || isInstalling}
            >
              <X size={18} />
            </button>
          </div>
          <div className="modal-body update-modal-body">
            <div className="update-status update-status-retrying">
              <RefreshCw size={14} className="spin" />
              <span>{waitingMessage}</span>
            </div>
          </div>
          <div className="modal-footer">
            <button
              className="btn btn-secondary"
              onClick={handleClose}
              disabled={isRestarting || isInstalling}
            >
              {t('common.cancel')}
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="modal-overlay update-overlay">
      <div className="modal update-modal" onClick={(event) => event.stopPropagation()}>
        <div className="modal-header">
          <h2 className="update-modal-title">
            <span className="update-icon">
              <Sparkles size={18} />
            </span>
            {modalTitle}
          </h2>
          <button
            className="modal-close"
            onClick={handleClose}
            aria-label={t('common.cancel')}
            disabled={isRestarting || isInstalling}
          >
            <X size={18} />
          </button>
        </div>
        <div className="modal-body update-modal-body">
          <div className="update-version">v{updateInfo.latest_version}</div>
          <p className="update-message">
            {t('update_notification.message', { current: updateInfo.current_version })}
          </p>

          {isDownloading && (
            <div className="update-progress-container">
              <div className="update-progress-bar-row">
                <div className="update-progress-bar">
                  <div
                    className="update-progress-fill"
                    style={{ width: `${clampedProgress}%` }}
                  />
                </div>
                {onCancelUpdate && (
                  <button
                    type="button"
                    className="update-progress-cancel"
                    onClick={onCancelUpdate}
                    title={t('update_notification.cancelDownload', 'Cancel download')}
                  >
                    <XCircle size={16} />
                  </button>
                )}
              </div>
              <span className="update-progress-text">
                {t('update_notification.downloading', 'Downloading...')} {clampedProgress}%
              </span>
            </div>
          )}

          {mergedRetryStatus && (
            <div className="update-status update-status-retrying" role="status">
              <RefreshCw size={14} className="spin" />
              <span>{mergedRetryStatus}</span>
            </div>
          )}

          {manualCommand && (
            <div className="update-deb-help">
              {isAuthorizing && (
                <p role="status">
                  {longWait ? t('update_notification.debAuthorizationDelayed') : t('update_notification.debAuthorizationHint')}
                </p>
              )}
              <p>{t('update_notification.debManualInstall')}</p>
              <code dir="ltr">{manualCommand}</code>
            </div>
          )}

          {showReadyBanner && (
            <div className="update-status update-status-success">
              <Check size={16} />
              <span>
                {t('update_notification.silentReady', {
                  version: updateInfo.latest_version,
                })}
              </span>
            </div>
          )}

          {showActionError && (
            <div className="update-status update-status-error">
              <span>
                {actionError || t('update_notification.autoUpdateFailed', 'Auto-update failed. You can download manually.')}
              </span>
              {actionErrorDetails && (
                <button
                  type="button"
                  className="update-error-toggle"
                  onClick={() => setShowErrorDetails((prev) => !prev)}
                >
                  {showErrorDetails
                    ? t('update_notification.hideErrorDetails', 'Hide details')
                    : t('update_notification.showErrorDetails', 'View details')}
                </button>
              )}
              {showErrorDetails && actionErrorDetails && (
                <span className="update-error-detail">{actionErrorDetails}</span>
              )}
            </div>
          )}

          {skipError && (
            <div className="update-status update-status-error">
              <span>{skipError}</span>
            </div>
          )}

          {formattedNotes && (
            <div className="release-notes">
              <h3 className="release-notes-title">{t('update_notification.whatsNew', "What's New")}</h3>
              <div className="release-notes-content">
                {formattedNotes}
              </div>
            </div>
          )}
        </div>
        <div className="modal-footer">
          <button
            className="btn btn-secondary"
            onClick={handleClose}
            disabled={isRestarting || isInstalling}
          >
            {isDownloading || isAuthorizing
              ? t('update_notification.later', 'Later')
              : showRestartAction
                ? t('update_notification.later', 'Later')
                : t('common.cancel')}
          </button>
          {showSkipAction && (
            <button
              className="btn btn-ghost"
              onClick={handleSkipUpdate}
              disabled={isSkipping || isRestarting || isInstalling}
            >
              {t('update_notification.skipThisVersion')}
            </button>
          )}
          {isError ? (
            <>
              {!manualDownloadOnly && (
                <button className="btn btn-secondary" onClick={handleRetryDownload}>
                  <RefreshCw size={16} />
                  {t('update_notification.retryDownload', 'Retry Download')}
                </button>
              )}
              <button className="btn btn-primary" onClick={handleFallbackDownload}>
                <Download size={16} />
                {t('update_notification.action')}
              </button>
            </>
          ) : isAuthorizing ? null : isInstalling ? (
            <button className="btn btn-primary" disabled>
              <RefreshCw size={16} className="spin" />
              {t('update_notification.installing', 'Installing...')}
            </button>
          ) : isRestarting ? (
            <button className="btn btn-primary" disabled>
              <RefreshCw size={16} className="spin" />
              {t('update_notification.restarting', 'Restarting...')}
            </button>
          ) : showRestartAction ? (
            <button className="btn btn-primary" onClick={handleRestartNow}>
              <RefreshCw size={16} />
              {t('update_notification.restartNow', 'Restart')}
            </button>
          ) : isDownloading ? (
            <button className="btn btn-primary" disabled>
              <RefreshCw size={16} className="spin" />
              {t('update_notification.downloading', 'Downloading...')}
            </button>
          ) : manualDownloadOnly && !checking ? (
            <button className="btn btn-primary" onClick={handleFallbackDownload}>
              <Download size={16} />
              {t('update_notification.action')}
            </button>
          ) : manualDownloadOnly ? null : (
            <button
              className="btn btn-primary"
              onClick={handleTriggerUpdate}
              disabled={!onPrimaryAction}
            >
              <Download size={16} />
              {t('update_notification.updateNow', 'Update Now')}
            </button>
          )}
        </div>
      </div>
    </div>
  );
};
