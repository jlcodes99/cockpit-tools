import { AccountAppearanceSetting } from './AccountAppearanceSetting';
import { UI_SCALE_OPTION_STRINGS as UI_SCALE_OPTIONS } from '../../utils/uiScale';
import type { SideNavLayoutMode } from '../../stores/useSideNavLayoutStore';
import './Settings.css';
import { ThemeColorSetting } from './ThemeColorSetting';
import { AppBackgroundSettings } from './AppBackgroundSettings';
import { SettingsDropdown } from './SettingsPresetDropdowns';
import { useUiConfigStore } from '../../stores/useUiConfigStore';
import type { SettingsGeneralPanelProps } from '../SettingsGeneralPanel';

export type SettingsAppearancePanelProps = SettingsGeneralPanelProps;

/** 外观设置：主题、主题色、背景、账号外观与界面显示密度。 */
export function SettingsAppearancePanel(props: SettingsAppearancePanelProps) {
  const {
    generalLoaded,
    reducedMotionEnabled,
    setReducedMotionEnabled,
    setSideNavLayoutMode,
    setTheme,
    setThemeColor,
    setTopRightAdVisible,
    setUiScale,
    sideNavLayoutMode,
    t,
    theme,
    themeColor,
    topRightAdVisible,
    uiScale,
  } = props;

  const { timeDisplayMode, setTimeDisplayMode } = useUiConfigStore();

  return (
    <>
      <AppBackgroundSettings />
      <fieldset
        className="settings-general-fieldset anim-tab-enter"
        disabled={!generalLoaded}
        aria-busy={!generalLoaded}
      >
        <div className="group-title">{t('settings.tabs.appearance', '外观')}</div>
        <div className="settings-group">

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.theme')}</div>
                  <div className="row-desc">{t('settings.general.themeDesc')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={theme}
                    options={[
                      { value: 'light', label: t('settings.general.themeLight') },
                      { value: 'dark', label: t('settings.general.themeDark') },
                      { value: 'system', label: t('settings.general.themeSystem') },
                    ]}
                    onChange={setTheme}
                    ariaLabel={t('settings.general.theme')}
                  />
                </div>
              </div>
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t('settings.general.themeColor', '主题色套件')}
                  </div>
                  <div className="row-desc">
                    {t(
                      'settings.general.themeColorDesc',
                      '在浅色/深色之上叠加配色包（Nord、Tokyo Night 等）'
                    )}
                  </div>
                </div>
                <div className="row-control">
                  <ThemeColorSetting value={themeColor} onChange={setThemeColor} />
                </div>
              </div>
              <AccountAppearanceSetting />
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.uiScale')}</div>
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
                  <div className="row-title">{t('settings.general.sideNavLayout', '侧边栏布局')}</div>
                  <div className="row-desc">{t('settings.general.sideNavLayoutDesc', '切换原始布局或经典布局')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={sideNavLayoutMode}
                    options={[
                      { value: 'original', label: t('settings.general.sideNavLayoutOriginal', '原始布局') },
                      { value: 'classic', label: t('settings.general.sideNavLayoutClassic', '经典布局') },
                    ]}
                    onChange={(nextValue) => setSideNavLayoutMode(nextValue as SideNavLayoutMode)}
                    ariaLabel={t('settings.general.sideNavLayout', '侧边栏布局')}
                  />
                </div>
              </div>
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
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
                  <label className="switch">
                    <input
                      type="checkbox"
                      checked={reducedMotionEnabled}
                      onChange={(event) => setReducedMotionEnabled(event.target.checked)}
                    />
                    <span className="slider"></span>
                  </label>
                </div>
              </div>
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.timeDisplayMode', '时间显示')}</div>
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
                  <div className="row-title">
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
                  <label className="switch">
                    <input
                      type="checkbox"
                      checked={topRightAdVisible}
                      onChange={(e) => setTopRightAdVisible(e.target.checked)}
                    />
                    <span className="slider"></span>
                  </label>
                </div>
              </div>
        </div>
      </fieldset>
    </>
  );
}
