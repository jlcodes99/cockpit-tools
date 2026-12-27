import { DialogFrame } from '../components/DialogFrame';
import { SettingsReleaseHistoryDialog } from './settings/SettingsReleaseHistoryDialog';
import { PlatformSettingsFind } from '../components/PlatformSettingsFind';
import { SettingsNetworkPanel } from './settings/SettingsNetworkPanel';
import { useEffect, useState, type CSSProperties, type ReactNode } from 'react';
import { useAppBackgroundStore } from '../stores/useAppBackgroundStore';
import { BACKGROUND_TONES } from '../utils/appBackground';
import { UnlockFireworksOverlay } from '../components/UnlockFireworksOverlay';
import { SettingsAccountTransferSection } from '../components/SettingsAccountTransferSection';
import { SettingsWebdavSyncSection } from '../components/SettingsWebdavSyncSection';
import { SettingsStorageOverviewSection } from '../components/SettingsStorageOverviewSection';
import { SettingsAboutPanel } from './settings/SettingsAboutPanel';
import { AntigravityMenuBarQuotaSelect } from '../components/AntigravityMenuBarQuotaSelect';
import { SingleSelectDropdown } from '../components/SingleSelectDropdown';
import './settings/Settings.css';
import { AlertCircle, RefreshCw } from 'lucide-react';
import type { MenuBarQuotaPlatform, useSettingsPageController } from "./SettingsPage";
import { useWorkspace } from '../components/workspace/WorkspaceProvider';
import { WorkspaceSettingsNavigation } from '../components/workspace/WorkspaceSettingsNavigation';
import { SettingsGeneralPanel } from "./SettingsGeneralPanel";
import { SettingsAppearancePanel } from "./settings/SettingsAppearancePanel";
import { SettingsPlatformsPanel, usePlatformSettingSections } from "./settings/SettingsPlatformsPanel";
import { DataDirectorySetting } from "./settings/DataDirectorySetting";
import type { PlatformId } from "../types/platform";


export type SettingsPageViewProps = ReturnType<typeof useSettingsPageController>;

// Changing the background strength only needs to repaint the surface, not rebuild the forms.
function SettingsSurface({ activeTab, children }: Pick<SettingsPageViewProps, 'activeTab'> & { children: ReactNode }) {
  const { preset, strength } = useAppBackgroundStore(state => state.record.settings);
  const tone = preset !== 'default' && preset !== 'custom' ? BACKGROUND_TONES[preset] : undefined;
  const style = tone ? { '--settings-skin': tone, '--settings-strength': strength / 100 } as CSSProperties : undefined;
  return (
    <main className="main-content workspace-settings" data-category={activeTab} data-skin={preset} style={style}>
      {children}
    </main>
  );
}

/** 渲染 SettingsPage 的界面；业务状态与动作统一由 Controller 提供。 */
export function SettingsPageView(props: SettingsPageViewProps) {
  const {
    activeTab,
    generalLoadFailed,
    loadGeneralConfig,
    loadUpdateSettings,
    updateSettingsLoadFailed,
    handleCloseMenuBarQuotaModal,
    handleConfirmMenuBarQuotaModal,
    menuBarQuotaDraftLayout,
    menuBarQuotaDraftPlatform,
    menuBarAntigravityAccounts,
    menuBarAntigravityMetricDraft,
    menuBarQuotaDraftShowPrefix,
    menuBarQuotaModalMode,
    menuBarQuotaModalOpen,
    menuBarQuotaPlatformOptions,
    reducedMotionEnabled,
    releaseHistoryOpen,
    setActiveTab,
    setMenuBarQuotaDraftLayout,
    setMenuBarQuotaDraftPlatform,
    setMenuBarAntigravityMetricDraft,
    setMenuBarQuotaDraftShowPrefix,
    showUnlockFireworks,
    t,
  } = props;

  const retryGeneral = generalLoadFailed && ['general', 'appearance', 'platforms', 'network'].includes(activeTab);
  const retryUpdates = activeTab === 'general' && updateSettingsLoadFailed;
  const { visit } = useWorkspace();
  const visibleSectionIds = usePlatformSettingSections(props.platformSettingsOrder);
  const [selectedPlatformId, setSelectedPlatformId] = useState<PlatformId | null>(null);
  const selectedSection = selectedPlatformId && visibleSectionIds.includes(selectedPlatformId)
    ? selectedPlatformId : visibleSectionIds[0] ?? null;
  const [dataVisited, setDataVisited] = useState(activeTab === 'data');
  const [platformsVisited, setPlatformsVisited] = useState(activeTab === 'platforms');
  useEffect(() => {
    if (activeTab === 'data') setDataVisited(true);
    if (activeTab === 'platforms') setPlatformsVisited(true);
  }, [activeTab]);
  return (
    <SettingsSurface activeTab={activeTab}>
      <WorkspaceSettingsNavigation activeTab={activeTab} setActiveTab={setActiveTab}
        platforms={visibleSectionIds} selectedPlatform={selectedSection} onPlatformChange={setSelectedPlatformId} />

      <div className="settings-container">
        <div className="settings-content">
          {activeTab !== 'about' && (
            <div className="settings-page-heading">
              <h2>{t('settings.tabs.' + activeTab)}</h2>
              {activeTab === 'platforms' && selectedSection &&
                <PlatformSettingsFind key={selectedSection} platform={selectedSection} />}
            </div>
          )}
          {(retryGeneral || retryUpdates) && (
            <div className="settings-load-error" role="alert">
              <AlertCircle size={16} />
              <span>{t('settings.loadFailed')}</span>
              <button className="btn btn-secondary" type="button" onClick={() => {
                if (retryGeneral) void loadGeneralConfig();
                if (retryUpdates) void loadUpdateSettings();
              }}>
                <RefreshCw size={14} />{t('common.retry')}
              </button>
            </div>
          )}
          {activeTab === 'general' && (
            <div className="anim-tab-enter">
              <SettingsGeneralPanel {...props} />
            </div>
          )}
          {activeTab === 'appearance' && (
            <div className="anim-tab-enter">
              <SettingsAppearancePanel {...props} />
            </div>
          )}
          {(platformsVisited || activeTab === 'platforms') && (
            <div className="anim-layered" hidden={activeTab !== 'platforms'}>
              <SettingsPlatformsPanel
                {...props}
                visibleSectionIds={visibleSectionIds}
                selectedPlatformId={selectedSection}
                onSelectedPlatformChange={id => {
                  if (id === selectedSection) return;
                  setSelectedPlatformId(id);
                  visit('settings:platform.' + id);
                }}
              />
            </div>
          )}

          {(dataVisited || activeTab === 'data') && (
            <div className="anim-layered" hidden={activeTab !== 'data'}>
              <SettingsStorageOverviewSection active={activeTab === 'data'} />
              <div className="settings-group">
                <DataDirectorySetting />
              </div>
              <SettingsAccountTransferSection />
              <SettingsWebdavSyncSection />
            </div>
          )}

          <SettingsNetworkPanel {...props} />
          {activeTab === 'about' && <SettingsAboutPanel {...props} />}
        </div>
      </div>
      {menuBarQuotaModalOpen && (
        <div className="modal-overlay">
          <DialogFrame className="modal settings-menu-bar-quota-modal"
            title={t('settings.general.menuBarQuotaModalTitle')}
            onClose={handleCloseMenuBarQuotaModal}>
            <div className="modal-body">
              <p className="settings-menu-bar-quota-modal-desc">
                {t(
                  'settings.general.menuBarQuotaModalDesc',
                  '跟随所选平台当前账号，显示可用窗口期的剩余额度；颜色由最低剩余额度决定。Codex API 服务 / API Key 账号始终显示 API 标签。'
                )}
              </p>
              <div className="settings-menu-bar-quota-modal-field">
                <span className="settings-menu-bar-quota-modal-label">
                  {t('settings.general.menuBarQuotaPlatform', '额度账号平台')}
                </span>
                <p className="settings-menu-bar-quota-modal-field-desc">
                  {t(
                    'settings.general.menuBarQuotaPlatformDesc',
                    '跟随该平台当前正在使用的账号，刷新或切换后自动更新'
                  )}
                </p>
                <SingleSelectDropdown
                  className="settings-dropdown settings-menu-bar-quota-modal-select"
                  value={menuBarQuotaDraftPlatform}
                  options={menuBarQuotaPlatformOptions.map((option) => ({
                    value: option.value,
                    label: option.label,
                  }))}
                  onChange={(nextValue) =>
                    setMenuBarQuotaDraftPlatform(nextValue as MenuBarQuotaPlatform)
                  }
                  ariaLabel={t('settings.general.menuBarQuotaPlatform', '额度账号平台')}
                />
              </div>
              <div className="settings-menu-bar-quota-modal-field">
                <span className="settings-menu-bar-quota-modal-label">
                  {t('settings.general.menuBarQuotaLayout', '额度布局')}
                </span>
                <p className="settings-menu-bar-quota-modal-field-desc">
                  {t(
                    'settings.general.menuBarQuotaLayoutDesc',
                    '横向单行使用较大字体；紧凑双行同时展示两种窗口期剩余额度，节省菜单栏占用空间，仅有一个窗口期时回落为横向单行。'
                  )}
                </p>
                <SingleSelectDropdown
                  className="settings-dropdown settings-menu-bar-quota-modal-select"
                  value={menuBarQuotaDraftLayout}
                  options={[
                    { value: 'horizontal', label: t('settings.general.menuBarQuotaLayoutHorizontal', '横向单行') },
                    { value: 'stacked', label: t('settings.general.menuBarQuotaLayoutStacked', '紧凑双行') },
                  ]}
                  onChange={(value) => setMenuBarQuotaDraftLayout(value === 'stacked' ? 'stacked' : 'horizontal')}
                  ariaLabel={t('settings.general.menuBarQuotaLayout', '额度布局')}
                />
                <div className="settings-menu-bar-quota-previews">
                  {(['horizontal', 'stacked'] as const).map((layout) => (
                    <label
                      key={layout}
                      className={`settings-menu-bar-quota-preview${menuBarQuotaDraftLayout === layout ? ' is-selected' : ''}`}
                    >
                      <input
                        type="radio"
                        name="menu-bar-quota-layout"
                        value={layout}
                        checked={menuBarQuotaDraftLayout === layout}
                        onChange={() => setMenuBarQuotaDraftLayout(layout)}
                        aria-label={layout === 'horizontal'
                          ? t('settings.general.menuBarQuotaLayoutHorizontal', '横向单行')
                          : t('settings.general.menuBarQuotaLayoutStacked', '紧凑双行')}
                      />
                      <div className="settings-menu-bar-quota-preview-bar" aria-hidden="true">
                        <span className="settings-menu-bar-quota-preview-icon" />
                        <span className={`settings-menu-bar-quota-preview-values ${layout}`}>
                          <span className="settings-menu-bar-quota-preview-window"><span>5h</span> <span>36%</span></span>
                          {layout === 'horizontal' && <span> · </span>}
                          <span className="settings-menu-bar-quota-preview-window"><span>{t('codex.localAccess.quotaPool.weeklyShort', '周')}</span> <span>64%</span></span>
                        </span>
                      </div>
                    </label>
                  ))}
                </div>
                <p className="settings-menu-bar-quota-modal-field-desc">
                  {t('settings.general.menuBarQuotaLayoutPreview', '布局示意，额度为示例数据')}
                </p>
              </div>
              {menuBarQuotaDraftPlatform === 'antigravity' && (
                <div className="settings-menu-bar-quota-modal-field">
                  <span className="settings-menu-bar-quota-modal-label">
                    {t('settings.general.menuBarAntigravityMetric')}
                  </span>
                  <AntigravityMenuBarQuotaSelect
                    accounts={menuBarAntigravityAccounts}
                    value={menuBarAntigravityMetricDraft}
                    onChange={setMenuBarAntigravityMetricDraft}
                  />
                </div>
              )}
              <div className="settings-menu-bar-quota-modal-field">
                <span className="settings-menu-bar-quota-modal-label">
                  {t('settings.general.menuBarAccountPrefix', '显示账号邮箱前 4 位')}
                </span>
                <p className="settings-menu-bar-quota-modal-field-desc">
                  {t(
                    'settings.general.menuBarAccountPrefixDesc',
                    '仅普通账号：关闭后不显示邮箱前缀。Codex API 服务 / API Key 仍会显示 API 标签'
                  )}
                </p>
                <SingleSelectDropdown
                  className="settings-dropdown settings-menu-bar-quota-modal-select"
                  value={menuBarQuotaDraftShowPrefix ? 'true' : 'false'}
                  options={[
                    { value: 'true', label: t('common.enable', '启用') },
                    { value: 'false', label: t('common.disable', '停用') },
                  ]}
                  onChange={(nextValue) => setMenuBarQuotaDraftShowPrefix(nextValue === 'true')}
                  ariaLabel={t('settings.general.menuBarAccountPrefix', '显示账号邮箱前 4 位')}
                />
              </div>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={handleCloseMenuBarQuotaModal}
              >
                {t('common.cancel', '取消')}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={handleConfirmMenuBarQuotaModal}
              >
                {menuBarQuotaModalMode === 'enable'
                  ? t('settings.general.menuBarQuotaConfirmEnable', '启用')
                  : t('common.save', '保存')}
              </button>
            </div>
          </DialogFrame>
        </div>
      )}
      {releaseHistoryOpen && <SettingsReleaseHistoryDialog {...props} />}
      {showUnlockFireworks && !reducedMotionEnabled && (
        <UnlockFireworksOverlay />
      )}
    </SettingsSurface>
  );
}
