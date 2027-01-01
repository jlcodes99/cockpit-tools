import { RefreshCw } from 'lucide-react';
import { OrcaNativeSettingsPanel } from '../../components/orca/OrcaNativeSettings';
import type { SettingsGeneralPanelProps } from '../SettingsGeneralPanel';
import { PlatformSettingsSection } from './PlatformSettingsSection';

export function SettingsOrcaPlatformPanel(
  props: SettingsGeneralPanelProps & { active?: boolean; keepMounted?: boolean },
) {
  const {
    active,
    keepMounted,
    getResetLabelByTarget,
    handlePickAppPath,
    handleResetAppPath,
    isAppPathResetDetecting,
    orcaAppPath,
    platformSettingsOrder,
    setOrcaAppPath,
    t,
  } = props;

  return (
    <PlatformSettingsSection platformId="orca" order={platformSettingsOrder.orca} active={active} keepMounted={keepMounted}>
      <div className="settings-group">
        <OrcaNativeSettingsPanel />

        <div className="settings-row orca-launch-path">
          <div className="row-label">
            <div className="row-title">{t('settings.general.orcaAppPath')}</div>
            <div className="row-desc">{t('settings.general.orcaAppPathDesc')}</div>
          </div>
          <div className="row-control row-control--grow">
            <input
              type="text"
              className="settings-input settings-input--path"
              value={orcaAppPath}
              title={orcaAppPath}
              placeholder={t('settings.general.codexAppPathPlaceholder')}
              onChange={(e) => setOrcaAppPath(e.target.value)}
            />
            <div className="orca-launch-path-actions">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => setOrcaAppPath('')}
                disabled={isAppPathResetDetecting('orca') || !orcaAppPath.trim()}
              >
                {t('common.clear')}
              </button>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => handlePickAppPath('orca')}
                disabled={isAppPathResetDetecting('orca')}
              >
                {t('settings.general.codexPathSelect')}
              </button>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => handleResetAppPath('orca')}
                disabled={isAppPathResetDetecting('orca')}
              >
                <RefreshCw
                  size={16}
                  className={isAppPathResetDetecting('orca') ? 'spin' : undefined}
                />
                {isAppPathResetDetecting('orca')
                  ? t('common.loading')
                  : getResetLabelByTarget('orca')}
              </button>
            </div>
          </div>
        </div>
      </div>
    </PlatformSettingsSection>
  );
}
