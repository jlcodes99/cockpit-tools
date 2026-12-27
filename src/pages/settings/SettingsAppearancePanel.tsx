import { InterfaceLayoutSetting } from '../../components/layout/InterfaceLayout';
import { UI_SCALE_OPTION_STRINGS as UI_SCALE_OPTIONS } from '../../utils/uiScale';
import './Settings.css';
import { Monitor } from 'lucide-react';
import { ThemeColorSetting, ThemeSetting } from './ThemeColorSetting';
import { AppBackgroundSettings } from './AppBackgroundSettings';
import { SettingsDropdown } from './SettingsPresetDropdowns';
import { useUiConfigStore } from '../../stores/useUiConfigStore';
import type { SettingsGeneralPanelProps } from '../SettingsGeneralPanel';
import { Switch } from '../../components/ui/Switch';

export type SettingsAppearancePanelProps = SettingsGeneralPanelProps;

/** 外观设置：主题、主题色、背景、账号外观与界面显示密度。 */
export function SettingsAppearancePanel(props: SettingsAppearancePanelProps) {
  const {
    generalLoaded,
    reducedMotionEnabled,
    setReducedMotionEnabled,
    setTheme,
    setThemeColor,
    setTopRightAdVisible,
    setUiScale,
    t,
    theme,
    themeColor,
    topRightAdVisible,
    uiScale,
  } = props;

  const { timeDisplayMode, setTimeDisplayMode } = useUiConfigStore();

  return (
    <>
      <InterfaceLayoutSetting />
      <fieldset
        className="settings-general-fieldset anim-tab-enter"
        disabled={!generalLoaded}
        aria-busy={!generalLoaded}
      >
        <ThemeSetting value={theme} onChange={setTheme} pack={themeColor} />
        <ThemeColorSetting value={themeColor} onChange={setThemeColor} />
      </fieldset>
      <AppBackgroundSettings />
      <fieldset className="settings-general-fieldset" disabled={!generalLoaded} aria-busy={!generalLoaded}>
        <h3 className="group-title"><Monitor size={17} aria-hidden />{t('settings.general.appearance')}</h3>
        <div className="settings-group">
          <div className="settings-row">
            <div className="row-label">
              <div className="row-title" data-workspace-field="settings.general.uiScale">{t('settings.general.uiScale')}</div>
              <div className="row-desc">{t('settings.general.uiScaleDesc')}</div>
            </div>
            <div className="row-control">
              <SettingsDropdown
                value={uiScale}
                options={UI_SCALE_OPTIONS.map((value) => ({
                  value,
                  label: `${Math.round(Number.parseFloat(value) * 100)}%`,
                }))}
                onChange={setUiScale}
                ariaLabel={t('settings.general.uiScale')}
              />
            </div>
          </div>
          <div className="settings-row">
            <div className="row-label">
              <div className="row-title" data-workspace-field="settings.general.reducedMotion">
                {t('settings.general.reducedMotion', '减少动画')}
              </div>
              <div className="row-desc">
                {t(
                  'settings.general.reducedMotionDesc',
                  '降低页面淡入、弹层过渡、阴影、模糊和平滑滚动，仅保留必要加载反馈'
                )}
              </div>
            </div>
            <div className="row-control">
              <Switch
                aria-label={t('settings.general.reducedMotion')}
                checked={reducedMotionEnabled}
                onChange={(event) => setReducedMotionEnabled(event.target.checked)}
              />
            </div>
          </div>
          <div className="settings-row">
            <div className="row-label">
              <div className="row-title" data-workspace-field="settings.general.timeDisplayMode">{t('settings.general.timeDisplayMode', '时间显示')}</div>
              <div className="row-desc">{t('settings.general.timeDisplayModeDesc', '账号卡片与列表中的时间区域显示内容（默认切换时间）')}</div>
            </div>
            <div className="row-control">
              <SettingsDropdown
                value={timeDisplayMode}
                options={[
                  { value: 'switch', label: t('accounts.lastSwitchTime', '切换时间') },
                  { value: 'refresh', label: t('accounts.refreshTime', '刷新时间') },
                ]}
                onChange={(nextValue) => setTimeDisplayMode(nextValue as 'switch' | 'refresh')}
                ariaLabel={t('settings.general.timeDisplayMode', '时间显示')}
              />
            </div>
          </div>
          <div className="settings-row">
            <div className="row-label">
              <div className="row-title" data-workspace-field="settings.general.topRightAdVisible">
                {t('settings.general.topRightAdVisible', '显示顶部推广')}
              </div>
              <div className="row-desc">
                {t(
                  'settings.general.topRightAdVisibleDesc',
                  '关闭后隐藏应用顶部推广位。'
                )}
              </div>
            </div>
            <div className="row-control">
              <Switch
                aria-label={t('settings.general.topRightAdVisible')}
                checked={topRightAdVisible}
                onChange={(e) => setTopRightAdVisible(e.target.checked)}
              />
            </div>
          </div>
        </div>
      </fieldset>
    </>
  );
}
