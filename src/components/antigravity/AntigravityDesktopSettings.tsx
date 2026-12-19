import { useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import {
  ANTIGRAVITY_COMMON_SETTINGS_VISIBLE_KEY,
  areDurableUiSettingsHydrated,
  hydrateDurableUiSettings,
  saveDurableUiSetting,
} from '../../utils/durableUiSettings';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { SingleSelectDropdown, type SingleSelectOption } from '../SingleSelectDropdown';
import './AntigravityDesktopSettings.css';

export interface AntigravityDesktopSettings {
  antigravity_desktop_chinese_enabled: boolean;
  antigravity_desktop_layout: 'software_engineering' | 'knowledge_work';
  antigravity_desktop_permission: 'request_review' | 'default' | 'auto' | 'turbo';
  antigravity_desktop_quota_capsule_enabled: boolean;
  antigravity_quota_agy_only: boolean;
}

// Restoring client preferences must not change how Cockpit queries quota.
const clientDefaults: Omit<AntigravityDesktopSettings, 'antigravity_quota_agy_only'> = {
  antigravity_desktop_chinese_enabled: false,
  antigravity_desktop_layout: 'software_engineering',
  antigravity_desktop_permission: 'request_review',
  antigravity_desktop_quota_capsule_enabled: false,
};

export function readAntigravityDesktopSettings(config?: Partial<AntigravityDesktopSettings>): AntigravityDesktopSettings {
  return {
    antigravity_quota_agy_only: config?.antigravity_quota_agy_only ?? false,
    antigravity_desktop_chinese_enabled: config?.antigravity_desktop_chinese_enabled ?? false,
    antigravity_desktop_layout: config?.antigravity_desktop_layout ?? 'software_engineering',
    antigravity_desktop_permission: config?.antigravity_desktop_permission ?? 'auto',
    antigravity_desktop_quota_capsule_enabled: config?.antigravity_desktop_quota_capsule_enabled ?? true,
  };
}

interface FieldsProps {
  settings: AntigravityDesktopSettings;
  onChange: (updates: Partial<AntigravityDesktopSettings>) => void;
  variant: 'overview' | 'general' | 'quick';
  disabled?: boolean;
}

interface DesktopSettingField {
  key: string;
  label: string;
  badge?: string;
  tooltip?: string;
  value: string;
  options: SingleSelectOption[];
  set: (value: string) => void;
}

export function AntigravityDesktopSettingsFields({ settings, onChange, variant, disabled }: FieldsProps) {
  const { t } = useTranslation();
  const fields: DesktopSettingField[] = [
    {
      key: 'language',
      label: t('antigravityLaunch.desktopLanguage'),
      tooltip: t('antigravityLaunch.desktopLanguageTooltip'),
      value: settings.antigravity_desktop_chinese_enabled ? 'zh-CN' : 'en',
      options: [
        { value: 'en', label: t('antigravityLaunch.desktopLanguageEnglish') },
        { value: 'zh-CN', label: t('antigravityLaunch.desktopLanguageChinese') },
      ],
      set: (value: string) => onChange({ antigravity_desktop_chinese_enabled: value === 'zh-CN' }),
    },
    {
      key: 'layout',
      label: t('antigravityLaunch.desktopLayout'),
      value: settings.antigravity_desktop_layout,
      options: [
        { value: 'software_engineering', label: t('antigravityLaunch.desktopLayoutEngineering') },
        { value: 'knowledge_work', label: t('antigravityLaunch.desktopLayoutKnowledge') },
      ],
      set: (value: string) => onChange({ antigravity_desktop_layout: value as AntigravityDesktopSettings['antigravity_desktop_layout'] }),
    },
    {
      key: 'permission',
      label: t('antigravityLaunch.desktopPermission'),
      value: settings.antigravity_desktop_permission,
      options: [
        { value: 'request_review', label: t('antigravityLaunch.desktopPermissionReview') },
        { value: 'default', label: t('antigravityLaunch.desktopPermissionDefault') },
        { value: 'auto', label: t('antigravityLaunch.desktopPermissionAuto') },
        { value: 'turbo', label: t('antigravityLaunch.desktopPermissionTurbo') },
      ],
      set: (value: string) => onChange({ antigravity_desktop_permission: value as AntigravityDesktopSettings['antigravity_desktop_permission'] }),
    },
    {
      key: 'quotaCapsule',
      label: t('antigravityLaunch.desktopQuotaCapsule'),
      badge: t('antigravityLaunch.desktopQuotaCapsuleRecommended'),
      tooltip: t('antigravityLaunch.desktopQuotaCapsuleTooltip'),
      value: settings.antigravity_desktop_quota_capsule_enabled ? 'enabled' : 'disabled',
      options: [
        {
          value: 'enabled',
          label: t('common.enabled'),
          title: t('antigravityLaunch.desktopQuotaCapsuleEnabledTooltip'),
        },
        { value: 'disabled', label: t('common.disabled') },
      ],
      set: (value: string) => onChange({ antigravity_desktop_quota_capsule_enabled: value === 'enabled' }),
    },
  ];
  const quick = variant === 'quick';
  const quotaLabel = t('antigravityLaunch.quotaAgyOnly');
  const quotaHint = t('antigravityLaunch.quotaSourceTooltip');
  const quotaHintId = useId();
  const classes = {
    overview: ['antigravity-common-setting', 'antigravity-common-setting-label', 'antigravity-common-setting-control', 'antigravity-common-select'],
    general: ['settings-row', 'row-label row-title', 'row-control', 'settings-dropdown'],
    quick: ['qs-row', 'qs-row-label', 'qs-row-control', 'qs-dropdown'],
  }[variant];
  const [rowClass, labelClass, controlClass, dropdownClass] = classes;
  const restoreLabel = t('antigravityLaunch.restoreDesktopDefaults');
  const overview = variant === 'overview';

  return (
    <>
      {fields.map(field => (
        <div className={rowClass} key={field.key}>
          <span
            className={`${labelClass}${field.badge ? ' antigravity-desktop-setting-label-with-badge' : ''}`}
            title={[field.label, field.badge, field.tooltip].filter(Boolean).join(' · ')}
          >
            {field.badge ? (
              <>
                <span className="antigravity-desktop-setting-label-text">{field.label}</span>
                <span className="antigravity-quota-capsule-recommended-badge">{field.badge}</span>
              </>
            ) : field.label}
          </span>
          <div className={controlClass}>
            <SingleSelectDropdown
              className={dropdownClass}
              variant={overview ? 'compact' : 'default'}
              ariaLabel={field.label}
              disabled={disabled}
              options={field.options}
              value={field.value}
              onChange={field.set}
            />
          </div>
        </div>
      ))}
      {!overview && (
        <>
          <div className={rowClass}>
            <div className={quick ? 'qs-row-label' : 'row-label'} title={quotaLabel}>
              <div className={quick ? undefined : 'row-title'}>{quotaLabel}</div>
              {!quick && <div className="row-desc" id={quotaHintId}>{quotaHint}</div>}
            </div>
            <div className={controlClass}>
              <label className={quick ? 'qs-switch' : 'switch'}>
                <input
                  type="checkbox"
                  role="switch"
                  aria-label={quotaLabel}
                  aria-describedby={quotaHintId}
                  checked={settings.antigravity_quota_agy_only}
                  disabled={disabled}
                  onChange={event => onChange({ antigravity_quota_agy_only: event.currentTarget.checked })}
                />
                <span className={quick ? 'qs-switch-slider' : 'slider'} />
              </label>
            </div>
          </div>
          {quick && <div className="qs-hint" id={quotaHintId}>{quotaHint}</div>}
        </>
      )}
      <div className={overview ? 'antigravity-common-settings-action' : rowClass}>
        <button
          type="button"
          className="btn btn-secondary btn-sm antigravity-desktop-restore"
          disabled={disabled}
          onClick={() => onChange(clientDefaults)}
          title={restoreLabel}
        >
          <span>{restoreLabel}</span>
        </button>
      </div>
    </>
  );
}

function useSaveCommonSettingsVisibility() {
  const { t } = useTranslation();
  const [saving, setSaving] = useState(false);
  const error = useModalErrorState();

  async function save(visible: boolean) {
    if (saving) return;
    setSaving(true);
    error.clear();
    try {
      await saveDurableUiSetting(ANTIGRAVITY_COMMON_SETTINGS_VISIBLE_KEY, visible ? '1' : '0');
    } catch (cause) {
      error.report(t('quickSettings.error.saveFailed', { error: String(cause) }));
    } finally {
      setSaving(false);
    }
  }

  return { saving, error, save };
}

export function AntigravityCommonSettingsVisibility({ variant }: { variant: 'general' | 'quick' }) {
  const { t } = useTranslation();
  const visible = useDurableUiSetting(ANTIGRAVITY_COMMON_SETTINGS_VISIBLE_KEY) !== '0';
  const { saving, error, save } = useSaveCommonSettingsVisibility();
  const descId = useId();
  const quick = variant === 'quick';
  const label = t('antigravityLaunch.showCommonSettings');
  const description = t('antigravityLaunch.showCommonSettingsHint');

  return (
    <>
      <div className={quick ? 'qs-row' : 'settings-row'}>
        <div className={quick ? 'qs-row-label' : 'row-label'}>
          <div className={quick ? undefined : 'row-title'}>{label}</div>
          {!quick && <div className="row-desc" id={descId}>{description}</div>}
        </div>
        <div className={quick ? 'qs-row-control' : 'row-control'}>
          <label className={quick ? 'qs-switch' : 'switch'}>
            <input
              type="checkbox"
              role="switch"
              aria-label={label}
              aria-describedby={descId}
              checked={visible}
              disabled={saving}
              onChange={event => void save(event.currentTarget.checked)}
            />
            <span className={quick ? 'qs-switch-slider' : 'slider'} />
          </label>
        </div>
      </div>
      {quick && <div className="qs-hint" id={descId}>{description}</div>}
      {error.message && <p className="antigravity-common-settings-error" role="alert">{error.message}</p>}
    </>
  );
}

export function AntigravityCommonSettings() {
  const visible = useDurableUiSetting(ANTIGRAVITY_COMMON_SETTINGS_VISIBLE_KEY) !== '0';
  const [loaded, setLoaded] = useState(areDurableUiSettingsHydrated);
  useEffect(() => {
    if (loaded) return;
    let disposed = false;
    void hydrateDurableUiSettings()
      .catch(cause => console.warn('[UI preferences]', cause))
      .finally(() => { if (!disposed) setLoaded(true); });
    return () => { disposed = true; };
  }, [loaded]);

  return loaded && visible ? <AntigravityCommonSettingsPanel /> : null;
}

function AntigravityCommonSettingsPanel() {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<AntigravityDesktopSettings | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [showHideConfirm, setShowHideConfirm] = useState(false);
  const visibility = useSaveCommonSettingsVisibility();
  const dialog = useRef<HTMLDivElement>(null);
  const dialogId = useId();
  const closeLabel = t('antigravityLaunch.hideCommonSettings');

  const closeConfirmation = () => {
    if (visibility.saving) return;
    visibility.error.clear();
    setShowHideConfirm(false);
  };
  useEscCloseTopmost(showHideConfirm, closeConfirmation, dialog);
  useModalFocusTrap(dialog, showHideConfirm);

  useEffect(() => {
    let disposed = false;
    let request = 0;
    const load = async () => {
      const version = ++request;
      try {
        const config = await invoke<AntigravityDesktopSettings>('get_general_config');
        if (!disposed && version === request) {
          setSettings(readAntigravityDesktopSettings(config));
          setError('');
        }
      } catch (cause) {
        if (!disposed && version === request) {
          setError(t('quickSettings.error.loadFailed', { error: String(cause) }));
        }
      }
    };
    void load();
    window.addEventListener('config-updated', load);
    return () => {
      disposed = true;
      window.removeEventListener('config-updated', load);
    };
  }, [t]);

  async function save(updates: Partial<AntigravityDesktopSettings>) {
    setSaving(true);
    setError('');
    try {
      await invoke('patch_general_config', { updates });
      setSettings(previous => previous && { ...previous, ...updates });
      window.dispatchEvent(new Event('config-updated'));
    } catch (cause) {
      setError(t('quickSettings.error.saveFailed', { error: String(cause) }));
    } finally {
      setSaving(false);
    }
  }

  return (
    <section className="antigravity-overview-settings" aria-label={t('common.commonSettings')}>
      <div className="antigravity-common-settings-controls">
        <AntigravityDesktopSettingsFields
          settings={settings ?? readAntigravityDesktopSettings()}
          variant="overview"
          disabled={!settings || saving}
          onChange={updates => void save(updates)}
        />
        <button
          type="button"
          className="btn btn-secondary icon-only antigravity-common-settings-close"
          aria-label={closeLabel}
          title={closeLabel}
          onClick={() => setShowHideConfirm(true)}
        >
          <X size={14} />
        </button>
      </div>
      {error && <div className="antigravity-common-settings-error" role="alert">{error}</div>}
      {!settings && !error && <div className="antigravity-common-settings-hint" role="status">{t('common.loading')}</div>}
      {showHideConfirm && createPortal(
        <div className="modal-overlay">
          <div
            ref={dialog}
            tabIndex={-1}
            className="modal antigravity-common-settings-confirm"
            role="dialog"
            aria-modal="true"
            aria-labelledby={`${dialogId}-title`}
            aria-describedby={`${dialogId}-description`}
          >
            <div className="modal-header">
              <h2 id={`${dialogId}-title`}>{closeLabel}</h2>
              <button type="button" className="modal-close" aria-label={t('common.close')}
                onClick={closeConfirmation} disabled={visibility.saving}>
                <X />
              </button>
            </div>
            <div className="modal-body">
              <p id={`${dialogId}-description`}>{t('antigravityLaunch.hideCommonSettingsConfirm')}</p>
              <ModalErrorMessage message={visibility.error.message} scrollKey={visibility.error.scrollKey} position="bottom" />
            </div>
            <div className="modal-footer">
              <button type="button" className="btn btn-secondary" onClick={closeConfirmation} disabled={visibility.saving}>
                {t('common.cancel')}
              </button>
              <button type="button" className="btn btn-primary" onClick={() => void visibility.save(false)} disabled={visibility.saving}>
                {t(visibility.saving ? 'common.processing' : 'common.close')}
              </button>
            </div>
          </div>
        </div>,
        document.body,
      )}
    </section>
  );
}
