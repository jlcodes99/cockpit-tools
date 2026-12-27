import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { RefreshCw, Settings2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  getOrcaNativeSettings,
  subscribeOrcaNativeSettings,
  updateOrcaNativeSettings,
} from '../../services/orcaService';
import type { OrcaNativeSettingsPatch, OrcaNativeSettingsView } from '../../types/orca';
import { ResponsiveDisclosure } from '../ResponsiveDisclosure';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { ORCA_PLATFORM_SPECS } from './orcaPlatformRegistry';
import { OrcaPlatformOrderButton } from './OrcaPlatformOrder';
import './OrcaNativeSettings.css';

const BUILTIN_DEFAULT_AGENT_OPTIONS = (() => {
  const seen = new Set<string>();
  const list: { value: string; label: string }[] = [];
  for (const spec of ORCA_PLATFORM_SPECS) {
    if (seen.has(spec.orcaAgentId)) continue;
    seen.add(spec.orcaAgentId);
    list.push({
      value: spec.orcaAgentId,
      label: spec.orcaAgentId === 'codebuddy' ? 'CodeBuddy' : spec.label,
    });
  }
  return list;
})();

function SettingRow({
  compact,
  label,
  desc,
  children,
}: {
  compact: boolean;
  label: ReactNode;
  desc?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className={compact ? 'qs-row' : 'settings-row'}>
      <div className={compact ? 'qs-row-label' : 'row-label'}>
        <span className={compact ? undefined : 'row-title'}>{label}</span>
        {!compact && desc && <div className="row-desc">{desc}</div>}
      </div>
      {children && <div className={compact ? 'qs-row-control' : 'row-control'}>{children}</div>}
    </div>
  );
}

export function OrcaNativeSettingsPanel({ compact = false }: { compact?: boolean }) {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<OrcaNativeSettingsView>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState(false);
  const request = useRef(0);

  const load = useCallback(async () => {
    const version = ++request.current;
    setBusy(true);
    setError('');
    setSaved(false);
    try {
      const data = await getOrcaNativeSettings();
      if (request.current === version) setSettings(data);
    } catch (err) {
      if (request.current === version) setError(String(err));
    } finally {
      if (request.current === version) setBusy(false);
    }
  }, []);

  useEffect(() => {
    void load();
    return () => {
      request.current += 1;
    };
  }, [load]);

  useEffect(() => subscribeOrcaNativeSettings((next) => {
    setSettings(next);
  }), []);

  async function save(patch: OrcaNativeSettingsPatch) {
    const version = ++request.current;
    setBusy(true);
    setError('');
    setSaved(false);
    try {
      const next = await updateOrcaNativeSettings(patch);
      if (request.current === version) {
        setSettings(next);
        setSaved(true);
      }
    } catch (err) {
      if (request.current === version) setError(String(err));
    } finally {
      if (request.current === version) setBusy(false);
    }
  }

  const dropdownClass = `${compact ? 'qs-dropdown' : 'settings-dropdown'} orca-native-settings-select`;
  const surfaceOptions = [
    { value: 'chat', label: t('orca.nativeSettings.surfaceChat') },
    { value: 'terminal', label: t('orca.nativeSettings.surfaceTerminal') },
  ];
  const agentOptions = [
    { value: '', label: t('orca.nativeSettings.agentAuto') },
    ...BUILTIN_DEFAULT_AGENT_OPTIONS,
  ];

  const feedback =
    error ||
    (saved
      ? settings?.runtimeConnected
        ? t('common.success')
        : t('orca.messages.savedForNextLaunch')
      : '');

  return (
    <>
      {settings && (
        <>
          <SettingRow
            compact={compact}
            label={t('orca.nativeSettings.defaultSurface')}
            desc={t('orca.nativeSettings.defaultSurfaceDesc')}
          >
            <SingleSelectDropdown
              className={dropdownClass}
              menuWidth={220}
              ariaLabel={t('orca.nativeSettings.defaultSurface')}
              value={settings.agentDefaultSurface === 'terminal' ? 'terminal' : 'chat'}
              disabled={busy}
              options={surfaceOptions}
              onChange={(value) =>
                void save({ agentDefaultSurface: value === 'terminal' ? 'terminal' : 'chat' })
              }
            />
          </SettingRow>
          <SettingRow
            compact={compact}
            label={t('orca.nativeSettings.defaultAgent')}
            desc={t('orca.nativeSettings.defaultAgentDesc')}
          >
            <div className="orca-native-settings-inline">
              <SingleSelectDropdown
                className={dropdownClass}
                menuWidth={240}
                ariaLabel={t('orca.nativeSettings.defaultAgent')}
                value={settings.defaultTuiAgent ?? ''}
                disabled={busy}
                options={agentOptions}
                onChange={(value) => void save({ defaultTuiAgent: value || null })}
              />
              <button
                type="button"
                className={compact ? 'qs-btn' : 'btn btn-secondary btn-icon'}
                disabled={busy}
                aria-label={t('common.refresh')}
                title={t('common.refresh')}
                onClick={() => void load()}
              >
                <RefreshCw size={14} className={busy ? 'loading-spinner' : undefined} aria-hidden="true" />
              </button>
            </div>
          </SettingRow>
          <SettingRow
            compact={compact}
            label={t('orca.platformOrder.title')}
            desc={t('orca.platformOrder.hint')}
          >
            <OrcaPlatformOrderButton compact={compact} />
          </SettingRow>
        </>
      )}
      {feedback && (
        <div
          className={`orca-native-settings-feedback${error ? ' is-error' : ''}`}
          role={error ? 'alert' : 'status'}
        >
          <span>{feedback}</span>
        </div>
      )}
    </>
  );
}

export function OrcaCommonSettings() {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<OrcaNativeSettingsView>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState('');
  const [savedOffline, setSavedOffline] = useState(false);

  useEffect(() => {
    let active = true;
    const unsub = subscribeOrcaNativeSettings((next) => {
      if (active) {
        setSettings(next);
        setError('');
      }
    });
    void getOrcaNativeSettings()
      .then((data) => {
        if (active) setSettings(data);
      })
      .catch((err) => {
        if (active) setError(String(err));
      })
      .finally(() => {
        if (active) setBusy(false);
      });
    return () => {
      active = false;
      unsub();
    };
  }, []);

  async function save(patch: OrcaNativeSettingsPatch) {
    setBusy(true);
    setError('');
    setSavedOffline(false);
    try {
      const next = await updateOrcaNativeSettings(patch);
      setSettings(next);
      setSavedOffline(!next.runtimeConnected);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ResponsiveDisclosure
      variant="settings"
      label={t('common.commonSettings')}
      icon={<Settings2 size={16} />}
      showLabel
    >
      <div className="orca-common-settings-controls">
        <div className="orca-common-settings-field">
          <span title={t('orca.nativeSettings.defaultSurface')}>
            {t('orca.nativeSettings.defaultSurface')}
          </span>
          <SingleSelectDropdown
            className="settings-dropdown orca-common-settings-select"
            menuWidth={200}
            ariaLabel={t('orca.nativeSettings.defaultSurface')}
            value={settings?.agentDefaultSurface === 'terminal' ? 'terminal' : 'chat'}
            disabled={busy || !settings}
            options={[
              { value: 'chat', label: t('orca.nativeSettings.surfaceChat') },
              { value: 'terminal', label: t('orca.nativeSettings.surfaceTerminal') },
            ]}
            onChange={(value) =>
              void save({ agentDefaultSurface: value === 'terminal' ? 'terminal' : 'chat' })
            }
          />
        </div>
        <div className="orca-common-settings-field">
          <span title={t('orca.nativeSettings.defaultAgent')}>
            {t('orca.nativeSettings.defaultAgent')}
          </span>
          <SingleSelectDropdown
            className="settings-dropdown orca-common-settings-select"
            menuWidth={220}
            ariaLabel={t('orca.nativeSettings.defaultAgent')}
            value={settings?.defaultTuiAgent ?? ''}
            disabled={busy || !settings}
            options={[
              { value: '', label: t('orca.nativeSettings.agentAuto') },
              ...BUILTIN_DEFAULT_AGENT_OPTIONS,
            ]}
            onChange={(value) => void save({ defaultTuiAgent: value || null })}
          />
        </div>
        <OrcaPlatformOrderButton />
      </div>

      {error ? (
        <div className="orca-common-settings-feedback is-error" role="alert">
          <span>{error}</span>
        </div>
      ) : (
        savedOffline && (
          <p className="orca-common-settings-feedback" role="status">
            {t('orca.messages.savedForNextLaunch')}
          </p>
        )
      )}
    </ResponsiveDisclosure>
  );
}
