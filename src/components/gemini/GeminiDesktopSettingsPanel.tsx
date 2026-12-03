import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Monitor, RefreshCw, Zap } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { GEMINI_DEFAULT_REFRESH_MINUTES, launchGeminiDesktop, openGeminiDesktopAccountPicker, type GeminiRefreshConfig } from '../../services/geminiDesktopService';
import { useGeminiAccountStore } from '../../stores/useGeminiAccountStore';
import type { GeminiDesktopClientInfo } from '../../types/geminiDesktop';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { GeminiSessionBoundaries } from './GeminiAccountDetailModal';
import '../../pages/GeminiDesktopPage.css';

export type GeminiDesktopSettingsVariant = 'quick' | 'general';

export function getGeminiClientStatusKey(info: GeminiDesktopClientInfo | null, failed: boolean) {
  if (failed && !info) return 'appPath.missing.checkFailed';
  switch (info?.status) {
    case 'available': return 'geminiDesktop.detected';
    case 'not_found': return 'appPath.missing.noInstallation';
    case 'unsupported': return 'geminiDesktop.launchUnavailable';
    default: return 'common.loading';
  }
}

function getGeminiClientStatusTone(info: GeminiDesktopClientInfo | null, failed: boolean): 'positive' | 'warning' | 'muted' {
  if (failed && !info) return 'warning';
  if (info?.status === 'available') return 'positive';
  if (info?.status === 'not_found' || info?.status === 'unsupported') return 'warning';
  return 'muted';
}

export function GeminiDesktopSettingsPanel({
  variant = 'general',
}: {
  variant?: GeminiDesktopSettingsVariant;
}) {
  const { t } = useTranslation();
  const { launchOnSwitch, setLaunchOnSwitch, clientInfo, clientError, clientLoading, fetchClientInfo } = useGeminiAccountStore();
  useEffect(() => { void fetchClientInfo(); }, [fetchClientInfo]);
  const refreshLabel = t('quickSettings.refreshInterval');
  const [minutes, setMinutes] = useState<number | null>(null);
  const [error, setError] = useState(false);
  const [saving, setSaving] = useState(false);
  const [launchState, setLaunchState] = useState<'pending' | 'failed' | null>(null);

  const reload = useCallback(async () => {
    setError(false);
    try {
      const config = await invoke<GeminiRefreshConfig>('get_general_config');
      setMinutes(config.gemini_desktop_auto_refresh_minutes ?? GEMINI_DEFAULT_REFRESH_MINUTES);
    } catch {
      setError(true);
    }
  }, []);

  useEffect(() => {
    void reload();
    const onConfigUpdated = () => { void reload(); };
    window.addEventListener('config-updated', onConfigUpdated);
    return () => window.removeEventListener('config-updated', onConfigUpdated);
  }, [reload]);

  const saveMinutes = async (value: string) => {
    const next = Number(value);
    if (!Number.isInteger(next) || (next !== -1 && (next < 1 || next > 999))) return;
    setSaving(true);
    setError(false);
    try {
      await invoke('patch_general_config', { updates: { gemini_desktop_auto_refresh_minutes: next } });
      setMinutes(next);
      window.dispatchEvent(new Event('config-updated'));
    } catch {
      setError(true);
    } finally {
      setSaving(false);
    }
  };

  const availableMinutes = [2, 5, 10, 15, 30];
  if (minutes != null && minutes > 0 && !availableMinutes.includes(minutes)) {
    availableMinutes.push(minutes);
  }
  const refreshOptions = [
    { value: '-1', label: t('common.disabled') },
    ...availableMinutes.map((value) => ({
      value: String(value),
      label: `${value} ${t('settings.general.minutes')}`,
    })),
  ];

  const statusText = t(getGeminiClientStatusKey(clientInfo, clientError), { app: t('nav.gemini') });
  const statusDisplay = clientInfo?.version ? `${statusText} · ${clientInfo.version}` : statusText;
  const statusTone = getGeminiClientStatusTone(clientInfo, clientError);
  const nativeAccountManagement = clientInfo?.native_account_management !== false;
  const usesAccountPicker = clientInfo?.account_picker === true;
  const switchHelp = usesAccountPicker ? t('geminiDesktop.accountPickerHelp')
    : nativeAccountManagement ? undefined : t('geminiDesktop.nativeAccountManagementUnavailable');

  const handleLaunch = async (openClient: () => Promise<void>) => {
    setLaunchState('pending');
    try {
      await openClient();
      setLaunchState(null);
      void fetchClientInfo();
    } catch {
      setLaunchState('failed');
    }
  };
  const launchButton = clientInfo?.status === 'available' && (
    <button
      className={variant === 'quick' ? 'qs-btn' : 'btn btn-secondary'}
      type="button"
      disabled={launchState === 'pending'}
      onClick={() => void handleLaunch(launchGeminiDesktop)}
    >
      {t(launchState === 'pending' ? 'common.loading' : 'common.open')}
    </button>
  );
  const pickerButton = (
    <button type="button" className={variant === 'quick' ? 'qs-btn' : 'btn btn-secondary'}
      disabled={launchState === 'pending' || clientInfo?.status !== 'available'}
      onClick={() => void handleLaunch(openGeminiDesktopAccountPicker)}>
      {t('geminiDesktop.openAccountPicker')}
    </button>
  );
  const launchError = launchState === 'failed' && (
    <div role="alert" className="gemini-desktop-settings-error">{t('geminiDesktop.launchFailed')}</div>
  );

  if (variant === 'quick') {
    return (
      <div className="gemini-desktop-quick-settings">
        <div className="qs-section">
          <div className="qs-row">
            <div className="qs-row-label">
              <Monitor size={15} aria-hidden="true" />
              <span>{t('geminiDesktop.title')}</span>
            </div>
            <div className="qs-row-control gemini-desktop-settings-client-controls">
              <span
                role="status"
                className={`gemini-desktop-status-badge gemini-desktop-status-badge--${statusTone}`}
                title={statusDisplay}
              >
                <span className="gemini-desktop-status-dot" aria-hidden="true" />
                <span className="gemini-desktop-ellipsis">{statusDisplay}</span>
              </span>
              {launchButton}
              {clientError && (
                <button
                  className="qs-btn"
                  type="button"
                  disabled={clientLoading}
                  onClick={() => void fetchClientInfo()}
                >
                  {t('common.retry')}
                </button>
              )}
            </div>
          </div>
          {launchError}

          <div className="qs-row">
            <div className="qs-row-label">
              <Zap size={15} aria-hidden="true" />
              <span>{t(usesAccountPicker ? 'common.shared.switchAccount' : 'geminiDesktop.launchOnSwitch')}</span>
            </div>
            <div className="qs-row-control" title={switchHelp}>
              {usesAccountPicker ? pickerButton : <label className="qs-switch">
                <input
                  type="checkbox"
                  checked={launchOnSwitch}
                  aria-label={t('geminiDesktop.launchOnSwitch')}
                  disabled={!nativeAccountManagement}
                  onChange={(event) => setLaunchOnSwitch(event.target.checked)}
                />
                <span className="qs-switch-slider" />
              </label>}
            </div>
          </div>
          {switchHelp && <p className="qs-hint qs-hint--compact">{switchHelp}</p>}

          <div className="qs-row">
            <div className="qs-row-label">
              <RefreshCw size={15} aria-hidden="true" />
              <span>{refreshLabel}</span>
            </div>
            <div className="qs-row-control">
              <SingleSelectDropdown
                className="qs-dropdown"
                ariaLabel={refreshLabel}
                value={String(minutes ?? GEMINI_DEFAULT_REFRESH_MINUTES)}
                disabled={minutes === null || saving}
                options={refreshOptions}
                onChange={(value) => void saveMinutes(value)}
              />
            </div>
          </div>

          {error && (
            <div role="alert" className="gemini-desktop-settings-error">
              <span>{t('common.failed')}</span>
              <button
                className="qs-btn"
                type="button"
                disabled={saving}
                onClick={() => void reload()}
              >
                {t('common.retry')}
              </button>
            </div>
          )}
        </div>

        <div className="qs-section">
          <div className="qs-hint qs-hint--compact">
            <GeminiSessionBoundaries compact />
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="gemini-desktop-settings-general">
      <div className="settings-row">
        <div className="row-label">
          <div className="row-title">{t('geminiDesktop.title')}</div>
        </div>
        <div className="row-control gemini-desktop-settings-client-controls">
          <span
            role="status"
            className={`gemini-desktop-status-badge gemini-desktop-status-badge--${statusTone}`}
            title={statusDisplay}
          >
            <span className="gemini-desktop-status-dot" aria-hidden="true" />
            <span className="gemini-desktop-ellipsis">{statusDisplay}</span>
          </span>
          {launchButton}
          {clientError && (
            <button
              className="btn btn-secondary"
              type="button"
              disabled={clientLoading}
              onClick={() => void fetchClientInfo()}
            >
              {t('common.retry')}
            </button>
          )}
        </div>
      </div>
      {launchError}

      <div className="settings-row">
        <div className="row-label">
          <div className="row-title">{t(usesAccountPicker ? 'common.shared.switchAccount' : 'geminiDesktop.launchOnSwitch')}</div>
          {switchHelp && <div className="row-desc">{switchHelp}</div>}
        </div>
        <div className="row-control">
          {usesAccountPicker ? pickerButton : <label className="switch">
            <input
              type="checkbox"
              checked={launchOnSwitch}
              aria-label={t('geminiDesktop.launchOnSwitch')}
              disabled={!nativeAccountManagement}
              onChange={(event) => setLaunchOnSwitch(event.target.checked)}
            />
            <span className="slider" />
          </label>}
        </div>
      </div>

      <div className="settings-row">
        <div className="row-label">
          <div className="row-title">{refreshLabel}</div>
          <div className="row-desc">{t('settings.general.autoRefreshDesc')}</div>
        </div>
        <div className="row-control">
          <SingleSelectDropdown
            ariaLabel={refreshLabel}
            value={String(minutes ?? GEMINI_DEFAULT_REFRESH_MINUTES)}
            disabled={minutes === null || saving}
            options={refreshOptions}
            onChange={(value) => void saveMinutes(value)}
          />
        </div>
      </div>

      {error && (
        <div className="settings-row" role="alert">
          <div className="row-label">
            <div className="row-title gemini-desktop-error-text">{t('common.failed')}</div>
          </div>
          <div className="row-control">
            <button
              className="btn btn-secondary"
              type="button"
              disabled={saving}
              onClick={() => void reload()}
            >
              {t('common.retry')}
            </button>
          </div>
        </div>
      )}

      <div className="settings-row settings-row--no-border gemini-desktop-settings-note-row">
        <GeminiSessionBoundaries />
      </div>
    </div>
  );
}
