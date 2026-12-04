import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { SingleSelectDropdown, type SingleSelectOption } from '../SingleSelectDropdown';
import './AntigravityDesktopSettings.css';

export interface AntigravityDesktopSettings {
  antigravity_desktop_chinese_enabled: boolean;
  antigravity_desktop_layout: 'software_engineering' | 'knowledge_work';
  antigravity_desktop_permission: 'request_review' | 'default' | 'auto' | 'turbo';
  antigravity_desktop_quota_capsule_enabled: boolean;
}

const clientDefaults: AntigravityDesktopSettings = {
  antigravity_desktop_chinese_enabled: false,
  antigravity_desktop_layout: 'software_engineering',
  antigravity_desktop_permission: 'request_review',
  antigravity_desktop_quota_capsule_enabled: false,
};

export function readAntigravityDesktopSettings(config?: Partial<AntigravityDesktopSettings>): AntigravityDesktopSettings {
  return {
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

export function AntigravityCommonSettings() {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<AntigravityDesktopSettings | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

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
      </div>
      {error && <div className="antigravity-common-settings-error" role="alert">{error}</div>}
      {!settings && !error && <div className="antigravity-common-settings-hint" role="status">{t('common.loading')}</div>}
    </section>
  );
}
