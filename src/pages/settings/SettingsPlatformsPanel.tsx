import { WORKBUDDY_REFRESH_MAX_MINUTES } from '../../utils/currentAccountRefresh';
import { AntigravityAutoSwitchFamilySettings } from '../../components/AntigravityAutoSwitchFamilySettings';
import { QoderLaunchPathFields } from '../../components/QoderCnLaunchDialog';
import { PlatformLaunchPathField } from '../../components/PlatformLaunchPathField';
import { AntigravityCommonSettingsVisibility, AntigravityDesktopSettingsFields } from '../../components/antigravity/AntigravityDesktopSettings';
import { AntigravitySshSyncSettingsControl } from '../../components/antigravity/AntigravitySshSyncSettingsControl';
import { AntigravityPowertoolsSyncControl } from '../../components/antigravity/AntigravityPowertoolsSyncControl';
import { LaunchPathSettingsButton } from '../../components/LaunchPathSettingsButton';
import { AutoSwitchAccountScopeSelector } from '../../components/AutoSwitchAccountScopeSelector';
import { setClaudeQuotaDisplayRemainingEnabled } from '../../utils/claudeQuotaDisplayPreference';
import './Settings.css';
import { Save, AlertCircle, RefreshCw } from 'lucide-react';
import { SettingsCodexPlatformPanel } from '../SettingsCodexPlatformPanel';
import { SettingsT3codePlatformPanel } from './SettingsT3codePlatformPanel';
import { SettingsOrcaPlatformPanel } from './SettingsOrcaPlatformPanel';
import { PlatformSettingsSection } from './PlatformSettingsSection';
import { CodebuddyCliSettings } from '../../components/codebuddy/CodebuddyCliSettings';
import { GeminiDesktopSettingsPanel } from '../../components/gemini/GeminiDesktopSettingsPanel';
import { GeneralPlatformProxySettings } from '../../components/PlatformProxySettings';
import { SettingsRefreshPresetDropdown, SettingsThresholdPresetDropdown } from './SettingsPresetDropdowns';
import { useEffect, useMemo, useState } from 'react';
import type { SettingsGeneralPanelProps } from '../SettingsGeneralPanel';
import { usePlatformLayoutStore } from '../../stores/usePlatformLayoutStore';
import type { PlatformId } from '../../types/platform';
import { platformSettingSections } from '../../utils/platformSettingsOrder';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { Switch } from '../../components/ui/Switch';
import { WorkspacePlatformStrip } from '../../components/workspace/WorkspacePlatformStrip';

export type SettingsPlatformsPanelProps = SettingsGeneralPanelProps & {
  visibleSectionIds: PlatformId[];
  selectedPlatformId: PlatformId | null;
  onSelectedPlatformChange: (platformId: PlatformId) => void;
};

export function usePlatformSettingSections(platformSettingsOrder: SettingsGeneralPanelProps['platformSettingsOrder']) {
  const disabledPlatformIds = usePlatformLayoutStore((state) => state.disabledPlatformIds);
  return useMemo(
    () => platformSettingSections(disabledPlatformIds)
      .sort((a, b) => (platformSettingsOrder[a] ?? 0) - (platformSettingsOrder[b] ?? 0)),
    [disabledPlatformIds, platformSettingsOrder],
  );
}

/** 平台设置：切换平台，保留已访问分区的草稿。 */
export function SettingsPlatformsPanel(props: SettingsPlatformsPanelProps) {
  const { visibleSectionIds, selectedPlatformId: effectiveSelectedPlatformId, onSelectedPlatformChange, ...panelProps } = props;
  const {
    antigravityAccountGroups,
    antigravityDualSwitchNoRestartEnabled,
    antigravityPowertoolsAutoSync,
    antigravityLaunchOnSwitch,
    antigravityDesktopSettings,
    antigravityScopeAccounts,
    antigravityScopeTypeOptions,
    antigravitySeamlessSwitchUnlocked,
    autoRefresh,
    autoRefreshCustomMode,
    autoRefreshIsPreset,
    autoSwitchAccountScopeMode,
    autoSwitchCreditsEnabled,
    autoSwitchCreditsThreshold,
    autoSwitchCreditsThresholdCustomMode,
    autoSwitchCreditsThresholdIsPreset,
    autoSwitchEnabled,
    autoSwitchWeeklyResetFirst,
    setAutoSwitchWeeklyResetFirst,
    autoSwitchSelectedAccountIds,
    autoSwitchThreshold,
    agFamilySettings,
    setAgFamilySettings,
    agWindowThresholdsEnabled,
    agFiveHourThreshold,
    agWeeklyThreshold,
    autoSwitchThresholdCustomMode,
    autoSwitchThresholdIsPreset,
    claudeAppPath,
    claudeAutoRefresh,
    claudeAutoRefreshCustomMode,
    claudeAutoRefreshIsPreset,
    claudeLaunchCandidates,
    claudeQuotaAlertEnabled,
    claudeQuotaAlertThreshold,
    claudeQuotaAlertThresholdCustomMode,
    claudeQuotaAlertThresholdIsPreset,
    claudeQuotaDisplayRemaining,
    claudeShareCodeSessionsOnSwitch,
    setClaudeShareCodeSessionsOnSwitch,
    codebuddyAutoRefresh,
    codebuddyAutoRefreshCustomMode,
    codebuddyAutoRefreshIsPreset,
    codebuddyCnAutoRefresh,
    codebuddyCnAutoRefreshCustomMode,
    codebuddyCnAutoRefreshIsPreset,
    codebuddyCnQuotaAlertEnabled,
    codebuddyCnQuotaAlertThreshold,
    codebuddyCnQuotaAlertThresholdCustomMode,
    codebuddyCnQuotaAlertThresholdIsPreset,
    codebuddyCnShareSessionsOnSwitch,
    codebuddyQuotaAlertEnabled,
    codebuddyQuotaAlertThreshold,
    codebuddyQuotaAlertThresholdCustomMode,
    codebuddyQuotaAlertThresholdIsPreset,
    codebuddyShareSessionsOnSwitch,
    cursorAppPath,
    cursorAutoRefresh,
    cursorAutoRefreshCustomMode,
    cursorAutoRefreshIsPreset,
    cursorQuotaAlertEnabled,
    cursorQuotaAlertThreshold,
    cursorQuotaAlertThresholdCustomMode,
    cursorQuotaAlertThresholdIsPreset,
    generalLoaded,
    getResetLabelByTarget,
    ghcpAutoRefresh,
    ghcpAutoRefreshCustomMode,
    ghcpAutoRefreshIsPreset,
    ghcpQuotaAlertEnabled,
    ghcpQuotaAlertThreshold,
    ghcpQuotaAlertThresholdCustomMode,
    ghcpQuotaAlertThresholdIsPreset,
    grokAutoRefresh,
    grokCliPath,
    grokCliSaving,
    grokCliStatus,
    grokCliStatusError,
    grokOpencodeAuthOverwriteOnSwitch,
    grokOpencodeSyncOnSwitch,
    grokQuotaAlertEnabled,
    grokQuotaAlertThreshold,
    grokSyncOfficialAuthOnSwitch,
    handlePickAppPath,
    handleResetAppPath,
    handleSelectClaudeLaunchCandidate,
    handleSelectTraeLaunchCandidate,
    hasActiveResetTasks,
    isAppPathResetDetecting,
    isMacOS,
    isWindows,
    kiroAppPath,
    kiroAutoRefresh,
    kiroAutoRefreshCustomMode,
    kiroAutoRefreshIsPreset,
    kiroQuotaAlertEnabled,
    kiroQuotaAlertThreshold,
    kiroQuotaAlertThresholdCustomMode,
    kiroQuotaAlertThresholdIsPreset,
    normalizeNumberInput,
    platformSettingsOrder,
    qoderAutoRefresh,
    qoderAutoRefreshCustomMode,
    qoderAutoRefreshIsPreset,
    qoderQuotaAlertEnabled,
    qoderQuotaAlertThreshold,
    qoderQuotaAlertThresholdCustomMode,
    qoderQuotaAlertThresholdIsPreset,
    qoderCnAutoRefresh,
    qoderCnAutoRefreshCustomMode,
    qoderCnAutoRefreshIsPreset,
    qoderCnQuotaAlertEnabled,
    qoderCnQuotaAlertThreshold,
    qoderCnQuotaAlertThresholdCustomMode,
    qoderCnQuotaAlertThresholdIsPreset,
    quotaAlertEnabled,
    quotaAlertThreshold,
    quotaAlertThresholdCustomMode,
    quotaAlertThresholdIsPreset,
    REFRESH_PRESET_VALUES,
    renderAccountLevelRefreshConfig,
    renderCurrentAccountRefreshRow,
    renderPlatformAutoRefreshRow,
    renderPlatformQuotaAlertRows,
    renderSessionSharingRow,
    renderTraeVariantSettingsGroup,
    sanitizeNumberInput,
    saveGrokCliPath,
    setAntigravityDualSwitchNoRestartEnabled,
    setAntigravityPowertoolsAutoSync,
    setAntigravityLaunchOnSwitch,
    setAntigravityDesktopSettings,
    setAutoRefresh,
    setAutoRefreshCustomMode,
    setAutoSwitchAccountScopeMode,
    setAutoSwitchCreditsEnabled,
    setAutoSwitchCreditsThreshold,
    setAutoSwitchCreditsThresholdCustomMode,
    setAutoSwitchEnabled,
    setAutoSwitchSelectedAccountIds,
    setAutoSwitchThreshold,
    setAgWindowThresholdsEnabled,
    setAgFiveHourThreshold,
    setAgWeeklyThreshold,
    setAutoSwitchThresholdCustomMode,
    setClaudeAppPath,
    setClaudeAutoRefresh,
    setClaudeAutoRefreshCustomMode,
    setClaudeQuotaAlertEnabled,
    setClaudeQuotaAlertThreshold,
    setClaudeQuotaAlertThresholdCustomMode,
    setClaudeQuotaDisplayRemaining,
    setCodebuddyAutoRefresh,
    setCodebuddyAutoRefreshCustomMode,
    setCodebuddyCnAutoRefresh,
    setCodebuddyCnAutoRefreshCustomMode,
    setCodebuddyCnQuotaAlertEnabled,
    setCodebuddyCnQuotaAlertThreshold,
    setCodebuddyCnQuotaAlertThresholdCustomMode,
    setCodebuddyCnShareSessionsOnSwitch,
    setCodebuddyQuotaAlertEnabled,
    setCodebuddyQuotaAlertThreshold,
    setCodebuddyQuotaAlertThresholdCustomMode,
    setCodebuddyShareSessionsOnSwitch,
    setCursorAppPath,
    setCursorAutoRefresh,
    setCursorAutoRefreshCustomMode,
    setCursorQuotaAlertEnabled,
    setCursorQuotaAlertThreshold,
    setCursorQuotaAlertThresholdCustomMode,
    setGhcpAutoRefresh,
    setGhcpAutoRefreshCustomMode,
    setGhcpQuotaAlertEnabled,
    setGhcpQuotaAlertThreshold,
    setGhcpQuotaAlertThresholdCustomMode,
    setGrokAutoRefresh,
    setGrokCliPath,
    setGrokCliStatusError,
    setGrokOpencodeAuthOverwriteOnSwitch,
    setGrokOpencodeSyncOnSwitch,
    setGrokQuotaAlertEnabled,
    setGrokQuotaAlertThreshold,
    setGrokSyncOfficialAuthOnSwitch,
    setKiroAppPath,
    setKiroAutoRefresh,
    setKiroAutoRefreshCustomMode,
    setKiroQuotaAlertEnabled,
    setKiroQuotaAlertThreshold,
    setKiroQuotaAlertThresholdCustomMode,
    setQoderAutoRefresh,
    setQoderAutoRefreshCustomMode,
    setQoderQuotaAlertEnabled,
    setQoderQuotaAlertThreshold,
    setQoderQuotaAlertThresholdCustomMode,
    setQoderCnAutoRefresh,
    setQoderCnAutoRefreshCustomMode,
    setQoderCnQuotaAlertEnabled,
    setQoderCnQuotaAlertThreshold,
    setQoderCnQuotaAlertThresholdCustomMode,
    setQuotaAlertEnabled,
    setQuotaAlertThreshold,
    setQuotaAlertThresholdCustomMode,
    setTraeAppPath,
    setTraeAutoRefresh,
    setTraeAutoRefreshCustomMode,
    setTraeCnAutoRefresh,
    setTraeCnAutoRefreshCustomMode,
    setTraeCnQuotaAlertEnabled,
    setTraeCnQuotaAlertThreshold,
    setTraeCnQuotaAlertThresholdCustomMode,
    setTraeQuotaAlertEnabled,
    setTraeQuotaAlertThreshold,
    setTraeQuotaAlertThresholdCustomMode,
    setTraeSoloAutoRefresh,
    setTraeSoloAutoRefreshCustomMode,
    setTraeSoloCnAutoRefresh,
    setTraeSoloCnAutoRefreshCustomMode,
    setTraeSoloCnQuotaAlertEnabled,
    setTraeSoloCnQuotaAlertThreshold,
    setTraeSoloCnQuotaAlertThresholdCustomMode,
    setTraeSoloQuotaAlertEnabled,
    setTraeSoloQuotaAlertThreshold,
    setTraeSoloQuotaAlertThresholdCustomMode,
    setVscodeAppPath,
    setWindsurfAppPath,
    setWindsurfAutoRefresh,
    setWindsurfAutoRefreshCustomMode,
    setWindsurfQuotaAlertEnabled,
    setWindsurfQuotaAlertThreshold,
    setWindsurfQuotaAlertThresholdCustomMode,
    setWorkbuddyAppPath,
    setWorkbuddyShareSessionsOnSwitch,
    setWorkbuddyAiShareSessionsOnSwitch,
    setZcodeAppPath,
    setZcodeAutoRefresh,
    setZcodeAutoRefreshCustomMode,
    setZedAppPath,
    setZedAutoRefresh,
    setZedAutoRefreshCustomMode,
    setZedQuotaAlertEnabled,
    setZedQuotaAlertThreshold,
    setZedQuotaAlertThresholdCustomMode,
    t,
    THRESHOLD_PRESET_VALUES,
    traeAppPath,
    traeAutoRefresh,
    traeAutoRefreshCustomMode,
    traeAutoRefreshIsPreset,
    traeCnAutoRefresh,
    traeCnAutoRefreshCustomMode,
    traeCnAutoRefreshIsPreset,
    traeCnQuotaAlertEnabled,
    traeCnQuotaAlertThreshold,
    traeCnQuotaAlertThresholdCustomMode,
    traeCnQuotaAlertThresholdIsPreset,
    traeLaunchCandidates,
    traeLaunchCandidatesTarget,
    traeQuotaAlertEnabled,
    traeQuotaAlertThreshold,
    traeQuotaAlertThresholdCustomMode,
    traeQuotaAlertThresholdIsPreset,
    traeSoloAutoRefresh,
    traeSoloAutoRefreshCustomMode,
    traeSoloAutoRefreshIsPreset,
    traeSoloCnAutoRefresh,
    traeSoloCnAutoRefreshCustomMode,
    traeSoloCnAutoRefreshIsPreset,
    traeSoloCnQuotaAlertEnabled,
    traeSoloCnQuotaAlertThreshold,
    traeSoloCnQuotaAlertThresholdCustomMode,
    traeSoloCnQuotaAlertThresholdIsPreset,
    traeSoloQuotaAlertEnabled,
    traeSoloQuotaAlertThreshold,
    traeSoloQuotaAlertThresholdCustomMode,
    traeSoloQuotaAlertThresholdIsPreset,
    vscodeAppPath,
    windsurfAppPath,
    windsurfAutoRefresh,
    windsurfAutoRefreshCustomMode,
    windsurfAutoRefreshIsPreset,
    windsurfQuotaAlertEnabled,
    windsurfQuotaAlertThreshold,
    windsurfQuotaAlertThresholdCustomMode,
    windsurfQuotaAlertThresholdIsPreset,
    workbuddyAppPath,
    workbuddyShareSessionsOnSwitch,
    workbuddyAiShareSessionsOnSwitch,
    minimaxCodeAppPath,
    minimaxCodeAutoRefresh,
    minimaxCodeAutoRefreshCustomMode,
    minimaxCodeAutoRefreshIsPreset,
    minimaxCodeQuotaAlertEnabled,
    minimaxCodeQuotaAlertThreshold,
    minimaxCodeQuotaAlertThresholdCustomMode,
    minimaxCodeQuotaAlertThresholdIsPreset,
    setMinimaxCodeAppPath,
    setMinimaxCodeAutoRefresh,
    setMinimaxCodeAutoRefreshCustomMode,
    setMinimaxCodeQuotaAlertEnabled,
    setMinimaxCodeQuotaAlertThreshold,
    setMinimaxCodeQuotaAlertThresholdCustomMode,
    zcodeAppPath,
    zcodeAutoRefresh,
    zcodeAutoRefreshCustomMode,
    zcodeAutoRefreshIsPreset,
    zedAppPath,
    zedAutoRefresh,
    zedAutoRefreshCustomMode,
    zedAutoRefreshIsPreset,
    zedQuotaAlertEnabled,
    zedQuotaAlertThreshold,
    zedQuotaAlertThresholdCustomMode,
    zedQuotaAlertThresholdIsPreset,
  } = panelProps;

  // Keep-alive: once a platform is opened, switching away only hides it so
  // unsaved drafts survive. Cost stays bounded by the platforms visited this session.
  const [visitedPlatformIds, setVisitedPlatformIds] = useState<PlatformId[]>([]);
  useEffect(() => {
    if (!effectiveSelectedPlatformId) return;
    setVisitedPlatformIds((previous) =>
      previous.includes(effectiveSelectedPlatformId)
        ? previous
        : [...previous, effectiveSelectedPlatformId],
    );
  }, [effectiveSelectedPlatformId]);
  const isVisitedPlatform = (platformId: PlatformId) => visitedPlatformIds.includes(platformId);

  const renderWorkbuddySessionSharing = (international: boolean) => {
    const label = international
      ? 'settings.general.workbuddyAiShareSessionsOnSwitch'
      : 'settings.general.workbuddyShareSessionsOnSwitch';
    const description = international
      ? 'settings.general.workbuddyAiShareSessionsOnSwitchDesc'
      : 'settings.general.workbuddyShareSessionsOnSwitchDesc';
    const setEnabled = international
      ? setWorkbuddyAiShareSessionsOnSwitch
      : setWorkbuddyShareSessionsOnSwitch;
    return (
      <div className="settings-row">
        <div className="row-label">
          <div
            className="row-title"
            title={t(label)}
            style={{ minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
          >
            {t(label)}
          </div>
          <div className="row-desc">{t(description)}</div>
        </div>
        <div className="row-control">
          <Switch
            aria-label={t(label)}
            checked={international ? workbuddyAiShareSessionsOnSwitch : workbuddyShareSessionsOnSwitch}
            onChange={(event) => setEnabled(event.target.checked)}
          />
        </div>
      </div>
    );
  };

  return (
    <fieldset
      className="settings-general-fieldset anim-layered"
      disabled={!generalLoaded}
      aria-busy={!generalLoaded}
    >
      {effectiveSelectedPlatformId && (
        <div className="workspace-settings-platform">
          <WorkspacePlatformStrip
            active={effectiveSelectedPlatformId}
            options={visibleSectionIds.map(id => ({
              id, label: getPlatformLabel(id, t), icon: renderPlatformIcon(id, 17),
            }))}
            label={t('settings.tabs.platforms')}
            moreLabel={t('nav.morePlatforms')}
            disabled={!generalLoaded}
            onChange={onSelectedPlatformChange}
          />
        </div>
      )}

            <div className="settings-platform-sections">
              <PlatformSettingsSection platformId={'antigravity'} active={effectiveSelectedPlatformId === 'antigravity'} keepMounted={isVisitedPlatform('antigravity')} order={platformSettingsOrder.antigravity}>
                <div className="settings-group">
                  <GeneralPlatformProxySettings platform="antigravity" />
                  <div className="settings-row"><PlatformLaunchPathField target="antigravity_cli" /></div>
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.autoRefresh')}</div>
                  <div className="row-desc">{t('settings.general.antigravityAutoRefreshDesc')}</div>
                </div>
                <div className="row-control">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                    {autoRefreshCustomMode ? (
                      <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                        <input
                          type="number"
                          min={1}
                          max={999}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={autoRefresh}
                          placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                          onChange={(e) => setAutoRefresh(sanitizeNumberInput(e.target.value))}
                        onBlur={() => {
                          const normalized = normalizeNumberInput(autoRefresh, 1, 999);
                          setAutoRefresh(normalized);
                          setAutoRefreshCustomMode(false);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            const normalized = normalizeNumberInput(autoRefresh, 1, 999);
                            setAutoRefresh(normalized);
                            setAutoRefreshCustomMode(false);
                          }
                        }}
                      />
                        <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                      </div>
                    ) : (
                      <SettingsRefreshPresetDropdown
                        value={autoRefresh}
                        isPreset={autoRefreshIsPreset}
                        setValue={setAutoRefresh}
                        setCustomMode={setAutoRefreshCustomMode}
                        disabledNonPreset={hasActiveResetTasks}
                        ariaLabel={t('settings.general.autoRefresh')}
                      />
                    )}
                  </div>
                  
                  {hasActiveResetTasks && (
                    <div style={{
                      display: 'flex',
                      alignItems: 'flex-start',
                      gap: '8px',
                      padding: '12px',
                      marginTop: '8px',
                      background: 'rgba(59, 130, 246, 0.1)',
                      borderRadius: '8px',
                      fontSize: '13px',
                      color: 'var(--accent)',
                      lineHeight: '1.5'
                    }}>
                      <AlertCircle size={16} style={{ marginTop: '2px', flexShrink: 0 }} />
                      <span>{t('settings.general.refreshIntervalLimited')}</span>
                    </div>
                  )}
                </div>
              </div>

	              {renderCurrentAccountRefreshRow('antigravity')}
	              {renderAccountLevelRefreshConfig('antigravity')}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t(
                      'settings.general.antigravityLaunchOnSwitch',
                      '切换时启动 Antigravity',
                    )}
                  </div>
                  <div className="row-desc">
                    {t(
                      'antigravityLaunch.quickSwitchSetting',
                    )}
                  </div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('settings.general.antigravityLaunchOnSwitch')}
                    checked={antigravityLaunchOnSwitch}
                    onChange={(e) => setAntigravityLaunchOnSwitch(e.target.checked)}
                  />
                </div>
              </div>

              <AntigravitySshSyncSettingsControl />
              <AntigravityPowertoolsSyncControl
                autoSync={antigravityPowertoolsAutoSync}
                onToggleAutoSync={setAntigravityPowertoolsAutoSync}
              />
              <div className="settings-row"><PlatformLaunchPathField target="antigravity_legacy" /></div>
              <AntigravityCommonSettingsVisibility variant="general" />
              <AntigravityDesktopSettingsFields
                settings={antigravityDesktopSettings}
                variant="general"
                onChange={updates => setAntigravityDesktopSettings(current => ({ ...current, ...updates }))}
              />
              <div className="settings-row"><PlatformLaunchPathField target="antigravity" /></div>

              {antigravitySeamlessSwitchUnlocked && (
                <div className="settings-row">
                  <div className="row-label">
                    <div className="row-title">
                      {t('settings.general.antigravityDualSwitchNoRestart')}
                    </div>
                    <div className="row-desc">
                      {t('settings.general.antigravityDualSwitchNoRestartDesc')}
                    </div>
                  </div>
                  <div className="row-control">
                    <Switch
                      aria-label={t('settings.general.antigravityDualSwitchNoRestart')}
                      checked={antigravityDualSwitchNoRestartEnabled}
                      onChange={(e) =>
                        setAntigravityDualSwitchNoRestartEnabled(e.target.checked)
                      }
                    />
                  </div>
                </div>
              )}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.autoSwitch.enable', '自动切号')}</div>
                  <div className="row-desc">{t('quickSettings.autoSwitch.hint', '此开关同时适用于 Antigravity 桌面端和 Antigravity IDE。监控的模型分组剩余额度小于等于阈值时可触发自动切号。开启 Credits 监控后，剩余 Credits 小于等于其阈值时也可触发。')}</div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('quickSettings.autoSwitch.enable')}
                    checked={autoSwitchEnabled}
                    onChange={(e) => setAutoSwitchEnabled(e.target.checked)}
                  />
                </div>
              </div>
              {autoSwitchEnabled && (
                <div className="settings-row">
                  <div className="row-label"><div className="row-title">{t('common.weeklyResetSoonFirst')}</div></div>
                  <div className="row-control">
                    <Switch
                      aria-label={t('common.weeklyResetSoonFirst')}
                      checked={autoSwitchWeeklyResetFirst} onChange={e => setAutoSwitchWeeklyResetFirst(e.target.checked)}
                    />
                  </div>
                </div>
              )}
              {autoSwitchEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.autoSwitch.threshold', '切号阈值')}</div>
                    <div className="row-desc">{t('quickSettings.autoSwitch.thresholdDesc', '任意模型配额低于此百分比时触发自动切号')}</div>
                  </div>
                  <div className="row-control">
                    {autoSwitchThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          max={100}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={autoSwitchThreshold}
                          placeholder={t('quickSettings.inputPercent', '输入百分比')}
                          onChange={(e) => setAutoSwitchThreshold(sanitizeNumberInput(e.target.value))}
                        onBlur={() => {
                          const normalized = normalizeNumberInput(autoSwitchThreshold, 0, 100);
                          setAutoSwitchThreshold(normalized);
                          setAutoSwitchThresholdCustomMode(false);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            const normalized = normalizeNumberInput(autoSwitchThreshold, 0, 100);
                            setAutoSwitchThreshold(normalized);
                            setAutoSwitchThresholdCustomMode(false);
                          }
                        }}
                      />
                        <span className="settings-input-unit">%</span>
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={autoSwitchThreshold}
                        isPreset={autoSwitchThresholdIsPreset}
                        setValue={setAutoSwitchThreshold}
                        setCustomMode={setAutoSwitchThresholdCustomMode}
                      />
                    )}
                  </div>
                </div>
              )}
              {autoSwitchEnabled && (
                <div className="settings-row">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.autoSwitch.windowThresholdsEnable')}</div>
                    <div className="row-desc">{t('quickSettings.autoSwitch.windowThresholdsHint')}</div>
                  </div>
                  <div className="row-control">
                    <Switch
                      checked={agWindowThresholdsEnabled}
                      aria-label={t('quickSettings.autoSwitch.windowThresholdsEnable')}
                      onChange={(event) => setAgWindowThresholdsEnabled(event.target.checked)}
                    />
                  </div>
                </div>
              )}
              {autoSwitchEnabled && agWindowThresholdsEnabled && ([
                ['fiveHourThreshold', agFiveHourThreshold, setAgFiveHourThreshold],
                ['weeklyThreshold', agWeeklyThreshold, setAgWeeklyThreshold],
              ] as const).map(([key, value, setValue]) => {
                const label = t(`quickSettings.autoSwitch.${key}`);
                return (
                  <div className="settings-row" key={key}>
                    <div className="row-label"><div className="row-title">{label}</div></div>
                    <div className="row-control settings-inline-input">
                      <input type="number" min={0} max={100} value={value} aria-label={label}
                        className="settings-select settings-select--input-mode settings-select--with-unit"
                        onChange={(event) => setValue(sanitizeNumberInput(event.target.value))}
                        onBlur={() => setValue(normalizeNumberInput(value || '5', 0, 100))} />
                      <span className="settings-input-unit">%</span>
                    </div>
                  </div>
                );
              })}
              {autoSwitchEnabled && <AntigravityAutoSwitchFamilySettings
                variant="general" config={agFamilySettings}
                onChange={(updates) => setAgFamilySettings((previous) => ({ ...previous, ...updates }))} />}
              {autoSwitchEnabled && (
                <div className="settings-row">
                  <div className="row-label">
                    <div className="row-title">
                      {t('quickSettings.autoSwitch.creditsEnable', '监控 Credits')}
                    </div>
                    <div className="row-desc">
                      {t('quickSettings.autoSwitch.creditsThresholdDesc', '剩余 Credits 小于等于此值时也会触发自动切号')}
                    </div>
                  </div>
                  <div className="row-control">
                    <Switch
                      aria-label={t('quickSettings.autoSwitch.creditsEnable')}
                      checked={autoSwitchCreditsEnabled}
                      onChange={(e) => setAutoSwitchCreditsEnabled(e.target.checked)}
                    />
                  </div>
                </div>
              )}
              {autoSwitchEnabled && autoSwitchCreditsEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">
                      {t('quickSettings.autoSwitch.creditsThreshold', 'Credits 阈值')}
                    </div>
                    <div className="row-desc">
                      {t('quickSettings.autoSwitch.creditsThresholdDesc', '剩余 Credits 小于等于此值时也会触发自动切号')}
                    </div>
                  </div>
                  <div className="row-control">
                    {autoSwitchCreditsThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          className="settings-select settings-select--input-mode"
                          value={autoSwitchCreditsThreshold}
                          placeholder={t('quickSettings.inputCredits', '输入 Credits')}
                          onChange={(e) =>
                            setAutoSwitchCreditsThreshold(sanitizeNumberInput(e.target.value))
                          }
                          onBlur={() => {
                            const normalized = normalizeNumberInput(autoSwitchCreditsThreshold, 0);
                            setAutoSwitchCreditsThreshold(normalized);
                            setAutoSwitchCreditsThresholdCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(autoSwitchCreditsThreshold, 0);
                              setAutoSwitchCreditsThreshold(normalized);
                              setAutoSwitchCreditsThresholdCustomMode(false);
                            }
                          }}
                        />
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={autoSwitchCreditsThreshold}
                        isPreset={autoSwitchCreditsThresholdIsPreset}
                        setValue={setAutoSwitchCreditsThreshold}
                        setCustomMode={setAutoSwitchCreditsThresholdCustomMode}
                        presets={['0', '5', '10', '20']}
                        defaultCustomValue="5"
                        unit=""
                      />
                    )}
                  </div>
                </div>
              )}
              {autoSwitchEnabled && (
                <div className="settings-row settings-row--align-start anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">
                      {t('settings.general.autoSwitchAccountScope')}
                    </div>
                    <div className="row-desc">
                      {t('settings.general.autoSwitchAccountScopeDesc')}
                    </div>
                  </div>
                  <div className="row-control row-control--grow">
                    <AutoSwitchAccountScopeSelector
                      mode={autoSwitchAccountScopeMode}
                      onModeChange={setAutoSwitchAccountScopeMode}
                      selectedAccountIds={autoSwitchSelectedAccountIds}
                      onSelectedAccountIdsChange={setAutoSwitchSelectedAccountIds}
                      accounts={antigravityScopeAccounts}
                      groups={antigravityAccountGroups}
                      typeOptions={antigravityScopeTypeOptions}
                      useDialog
                    />
                  </div>
                </div>
              )}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                  <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('quickSettings.quotaAlert.enable')}
                    checked={quotaAlertEnabled}
                    onChange={(e) => setQuotaAlertEnabled(e.target.checked)}
                  />
                </div>
              </div>
              {quotaAlertEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                    <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                  </div>
                  <div className="row-control">
                    {quotaAlertThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          max={100}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={quotaAlertThreshold}
                          placeholder={t('quickSettings.inputPercent', '输入百分比')}
                          onChange={(e) => setQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(quotaAlertThreshold, 0, 100);
                            setQuotaAlertThreshold(normalized);
                            setQuotaAlertThresholdCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(quotaAlertThreshold, 0, 100);
                              setQuotaAlertThreshold(normalized);
                              setQuotaAlertThresholdCustomMode(false);
                            }
                          }}
                        />
                        <span className="settings-input-unit">%</span>
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={quotaAlertThreshold}
                        isPreset={quotaAlertThresholdIsPreset}
                        setValue={setQuotaAlertThreshold}
                        setCustomMode={setQuotaAlertThresholdCustomMode}
                      />
                    )}
                  </div>
                </div>
              )}
            </div>

              </PlatformSettingsSection>

              <SettingsCodexPlatformPanel {...panelProps} active={effectiveSelectedPlatformId === 'codex'} keepMounted={isVisitedPlatform('codex')} />

              <PlatformSettingsSection platformId={'claude_manager'} active={effectiveSelectedPlatformId === 'claude_manager'} keepMounted={isVisitedPlatform('claude_manager')} order={platformSettingsOrder.claude_manager}>
                <div className="settings-group">
                  <GeneralPlatformProxySettings platform="claude" />
                  <div className="settings-row"><PlatformLaunchPathField target="claude_cli" /></div>
                  {renderPlatformAutoRefreshRow({
                    title: t(
                      'settings.general.claudeAutoRefresh',
                      'Claude 自动刷新配额',
                    ),
                    description: t(
                      'settings.general.claudeAutoRefreshDesc',
                      '后台自动更新 Claude 账号配额缓存',
                    ),
                    value: claudeAutoRefresh,
                    setValue: setClaudeAutoRefresh,
                    customMode: claudeAutoRefreshCustomMode,
                    setCustomMode: setClaudeAutoRefreshCustomMode,
                    isPreset: claudeAutoRefreshIsPreset,
                  })}
                  {renderCurrentAccountRefreshRow('claude')}
                  {renderAccountLevelRefreshConfig('claude')}
                  {(isMacOS || isWindows) && (
                    <div className="settings-row">
                      <div className="row-label">
                        <div className="row-title">{t('settings.general.claudeShareCodeSessionsOnSwitch')}</div>
                        <div className="row-desc">{t('settings.general.claudeShareCodeSessionsOnSwitchDesc')}</div>
                      </div>
                      <div className="row-control">
                        <Switch
                          aria-label={t('settings.general.claudeShareCodeSessionsOnSwitch')}
                          checked={claudeShareCodeSessionsOnSwitch}
                          onChange={(event) => setClaudeShareCodeSessionsOnSwitch(event.target.checked)}
                        />
                      </div>
                    </div>
                  )}
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">
                        {t(
                          'settings.general.claudeQuotaDisplayRemaining',
                          'Claude 额度显示剩余%',
                        )}
                      </div>
                      <div className="row-desc">
                        {t(
                          'settings.general.claudeQuotaDisplayRemainingDesc',
                          '默认显示已用百分比；开启后改为显示剩余百分比。自动切号与预警仍按已用比例计算。',
                        )}
                      </div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('settings.general.claudeQuotaDisplayRemaining')}
                        checked={claudeQuotaDisplayRemaining}
                        onChange={(e) => {
                          const enabled = e.target.checked;
                          setClaudeQuotaDisplayRemaining(enabled);
                          setClaudeQuotaDisplayRemainingEnabled(enabled);
                        }}
                      />
                    </div>
                  </div>
                  <div className="settings-row settings-row--align-start">
                    <div className="row-label">
                      <div className="row-title">
                        {t('settings.general.claudeAppPath', 'Claude Desktop 启动目标')}
                      </div>
                      <div className="row-desc">
                        {isWindows ? t('settings.general.claudeAppPathDesc') : t('settings.general.codexAppPathDesc')}
                      </div>
                    </div>
                    <div className="row-control row-control--grow settings-claude-launch-control">
                      <div className="settings-claude-launch-row">
                        <input
                          type="text"
                          className="settings-input settings-input--path"
                          value={claudeAppPath}
                          placeholder={isWindows
                            ? t('quickSettings.claude.appTargetPlaceholder')
                            : t('settings.general.codexAppPathPlaceholder')}
                          onChange={(e) => setClaudeAppPath(e.target.value)}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => handlePickAppPath('claude')}
                          disabled={isAppPathResetDetecting('claude')}
                        >
                          {t('settings.general.codexPathSelect', '选择')}
                        </button>
                        <button
                          className="btn btn-secondary"
                          onClick={() => handleResetAppPath('claude')}
                          disabled={isAppPathResetDetecting('claude')}
                        >
                          <RefreshCw
                            size={16}
                            className={isAppPathResetDetecting('claude') ? 'spin' : undefined}
                          />
                          {isAppPathResetDetecting('claude')
                            ? t('common.loading', '加载中...')
                            : getResetLabelByTarget('claude')}
                        </button>
                      </div>
                      {claudeLaunchCandidates.length > 0 ? (
                        <div className="settings-claude-candidate-list">
                          {claudeLaunchCandidates.map((candidate) => (
                            <button
                              key={`${candidate.target_type}:${candidate.target}`}
                              type="button"
                              className={`settings-claude-candidate-item${
                                claudeAppPath.trim() === candidate.target ? ' selected' : ''
                              }`}
                              onClick={() => handleSelectClaudeLaunchCandidate(candidate)}
                            >
                              <div className="settings-claude-candidate-main">
                                <span>{candidate.label || 'Claude Desktop'}</span>
                                <span className="settings-claude-candidate-badge">
                                  {candidate.target_type === 'windows_app'
                                    ? t('appPath.missing.windowsApp', 'Microsoft Store')
                                    : 'EXE'}
                                </span>
                              </div>
                              <div className="settings-claude-candidate-target">
                                {candidate.target}
                              </div>
                              {!candidate.supports_multi_instance ? (
                                <div className="settings-claude-candidate-note">
                                  {t(
                                    'appPath.missing.defaultOnly',
                                    '仅适用于默认桌面端；应用多开请选择真实 Claude.exe',
                                  )}
                                </div>
                              ) : null}
                            </button>
                          ))}
                        </div>
                      ) : null}
                    </div>
                  </div>
                  {renderPlatformQuotaAlertRows({
                    enabled: claudeQuotaAlertEnabled,
                    setEnabled: setClaudeQuotaAlertEnabled,
                    threshold: claudeQuotaAlertThreshold,
                    setThreshold: setClaudeQuotaAlertThreshold,
                    customMode: claudeQuotaAlertThresholdCustomMode,
                    setCustomMode: setClaudeQuotaAlertThresholdCustomMode,
                    isPreset: claudeQuotaAlertThresholdIsPreset,
                  })}
                </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'github-copilot'} active={effectiveSelectedPlatformId === 'github-copilot'} keepMounted={isVisitedPlatform('github-copilot')} order={platformSettingsOrder['github-copilot']}>
                <div className="settings-group">
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.ghcpAutoRefresh', 'GitHub Copilot 自动刷新配额')}</div>
                  <div className="row-desc">{t('settings.general.ghcpAutoRefreshDesc', '后台自动更新频率')}</div>
                </div>
                <div className="row-control">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                    {ghcpAutoRefreshCustomMode ? (
                      <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                        <input
                          type="number"
                          min={1}
                          max={999}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={ghcpAutoRefresh}
                          placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                          onChange={(e) => setGhcpAutoRefresh(sanitizeNumberInput(e.target.value))}
                        onBlur={() => {
                          const normalized = normalizeNumberInput(ghcpAutoRefresh, 1, 999);
                          setGhcpAutoRefresh(normalized);
                          setGhcpAutoRefreshCustomMode(false);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            const normalized = normalizeNumberInput(ghcpAutoRefresh, 1, 999);
                            setGhcpAutoRefresh(normalized);
                            setGhcpAutoRefreshCustomMode(false);
                          }
                        }}
                      />
                        <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                      </div>
                    ) : (
                      <SettingsRefreshPresetDropdown
                        value={ghcpAutoRefresh}
                        isPreset={ghcpAutoRefreshIsPreset}
                        setValue={setGhcpAutoRefresh}
                        setCustomMode={setGhcpAutoRefreshCustomMode}
                      />
                    )}
                  </div>
                </div>
              </div>

              {renderCurrentAccountRefreshRow('ghcp')}
              {renderAccountLevelRefreshConfig('ghcp')}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.vscodeAppPath', 'VS Code 启动路径')}</div>
                  <div className="row-desc">{t('settings.general.vscodeAppPathDesc', '留空则使用默认路径')}</div>
                </div>
                <div className="row-control row-control--grow">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                    <input
                      type="text"
                      className="settings-input settings-input--path"
                      value={vscodeAppPath}
                      placeholder={t('settings.general.vscodeAppPathPlaceholder', '默认路径')}
                      onChange={(e) => setVscodeAppPath(e.target.value)}
                    />
                    <button
                      className="btn btn-secondary"
                      onClick={() => handlePickAppPath('vscode')}
                      disabled={isAppPathResetDetecting('vscode')}
                    >
                      {t('settings.general.vscodePathSelect', '选择')}
                    </button>
                    <button
                      className="btn btn-secondary"
                      onClick={() => handleResetAppPath('vscode')}
                      disabled={isAppPathResetDetecting('vscode')}
                    >
                      <RefreshCw size={16} className={isAppPathResetDetecting('vscode') ? 'spin' : undefined} />
                      {isAppPathResetDetecting('vscode')
                        ? t('common.loading', '加载中...')
                        : getResetLabelByTarget('vscode')}
                    </button>
                  </div>
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                  <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('quickSettings.quotaAlert.enable')}
                    checked={ghcpQuotaAlertEnabled}
                    onChange={(e) => setGhcpQuotaAlertEnabled(e.target.checked)}
                  />
                </div>
              </div>
              {ghcpQuotaAlertEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                    <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                  </div>
                  <div className="row-control">
                    {ghcpQuotaAlertThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          max={100}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={ghcpQuotaAlertThreshold}
                          placeholder={t('quickSettings.inputPercent', '输入百分比')}
                          onChange={(e) => setGhcpQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(ghcpQuotaAlertThreshold, 0, 100);
                            setGhcpQuotaAlertThreshold(normalized);
                            setGhcpQuotaAlertThresholdCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(ghcpQuotaAlertThreshold, 0, 100);
                              setGhcpQuotaAlertThreshold(normalized);
                              setGhcpQuotaAlertThresholdCustomMode(false);
                            }
                          }}
                        />
                        <span className="settings-input-unit">%</span>
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={ghcpQuotaAlertThreshold}
                        isPreset={ghcpQuotaAlertThresholdIsPreset}
                        setValue={setGhcpQuotaAlertThreshold}
                        setCustomMode={setGhcpQuotaAlertThresholdCustomMode}
                      />
                    )}
                  </div>
                </div>
              )}
            </div>

              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'windsurf'} active={effectiveSelectedPlatformId === 'windsurf'} keepMounted={isVisitedPlatform('windsurf')} order={platformSettingsOrder.windsurf}>
                <div className="settings-group">
                  <GeneralPlatformProxySettings platform="windsurf" />
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.windsurfAutoRefresh', 'Windsurf 自动刷新配额')}</div>
                  <div className="row-desc">{t('settings.general.windsurfAutoRefreshDesc', '后台自动更新频率')}</div>
                </div>
                <div className="row-control">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                    {windsurfAutoRefreshCustomMode ? (
                      <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                        <input
                          type="number"
                          min={1}
                          max={999}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={windsurfAutoRefresh}
                          placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                          onChange={(e) => setWindsurfAutoRefresh(sanitizeNumberInput(e.target.value))}
                        onBlur={() => {
                          const normalized = normalizeNumberInput(windsurfAutoRefresh, 1, 999);
                          setWindsurfAutoRefresh(normalized);
                          setWindsurfAutoRefreshCustomMode(false);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            const normalized = normalizeNumberInput(windsurfAutoRefresh, 1, 999);
                            setWindsurfAutoRefresh(normalized);
                            setWindsurfAutoRefreshCustomMode(false);
                          }
                        }}
                      />
                        <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                      </div>
                    ) : (
                      <SettingsRefreshPresetDropdown
                        value={windsurfAutoRefresh}
                        isPreset={windsurfAutoRefreshIsPreset}
                        setValue={setWindsurfAutoRefresh}
                        setCustomMode={setWindsurfAutoRefreshCustomMode}
                      />
                    )}
                  </div>
                </div>
              </div>

              {renderCurrentAccountRefreshRow('windsurf')}
              {renderAccountLevelRefreshConfig('windsurf')}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.windsurfAppPath', 'Windsurf 启动路径')}</div>
                  <div className="row-desc">{t('settings.general.windsurfAppPathDesc', '留空则使用默认路径')}</div>
                </div>
                <div className="row-control row-control--grow">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                    <input
                      type="text"
                      className="settings-input settings-input--path"
                      value={windsurfAppPath}
                      placeholder={t('settings.general.windsurfAppPathPlaceholder', '默认路径')}
                      onChange={(e) => setWindsurfAppPath(e.target.value)}
                    />
                    <button
                      className="btn btn-secondary"
                      onClick={() => handlePickAppPath('windsurf')}
                      disabled={isAppPathResetDetecting('windsurf')}
                    >
                      {t('settings.general.windsurfPathSelect', '选择')}
                    </button>
                    <button
                      className="btn btn-secondary"
                      onClick={() => handleResetAppPath('windsurf')}
                      disabled={isAppPathResetDetecting('windsurf')}
                    >
                      <RefreshCw size={16} className={isAppPathResetDetecting('windsurf') ? 'spin' : undefined} />
                      {isAppPathResetDetecting('windsurf')
                        ? t('common.loading', '加载中...')
                        : getResetLabelByTarget('windsurf')}
                    </button>
                  </div>
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                  <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('quickSettings.quotaAlert.enable')}
                    checked={windsurfQuotaAlertEnabled}
                    onChange={(e) => setWindsurfQuotaAlertEnabled(e.target.checked)}
                  />
                </div>
              </div>
              {windsurfQuotaAlertEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                    <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                  </div>
                  <div className="row-control">
                    {windsurfQuotaAlertThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          max={100}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={windsurfQuotaAlertThreshold}
                          placeholder={t('quickSettings.inputPercent', '输入百分比')}
                          onChange={(e) => setWindsurfQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(windsurfQuotaAlertThreshold, 0, 100);
                            setWindsurfQuotaAlertThreshold(normalized);
                            setWindsurfQuotaAlertThresholdCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(windsurfQuotaAlertThreshold, 0, 100);
                              setWindsurfQuotaAlertThreshold(normalized);
                              setWindsurfQuotaAlertThresholdCustomMode(false);
                            }
                          }}
                        />
                        <span className="settings-input-unit">%</span>
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={windsurfQuotaAlertThreshold}
                        isPreset={windsurfQuotaAlertThresholdIsPreset}
                        setValue={setWindsurfQuotaAlertThreshold}
                        setCustomMode={setWindsurfQuotaAlertThresholdCustomMode}
                      />
                    )}
                  </div>
                </div>
              )}
            </div>

              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'kiro'} active={effectiveSelectedPlatformId === 'kiro'} keepMounted={isVisitedPlatform('kiro')} order={platformSettingsOrder.kiro}>
                <div className="settings-group">
                  <GeneralPlatformProxySettings platform="kiro" />
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.kiroAutoRefresh', 'Kiro 自动刷新配额')}</div>
                  <div className="row-desc">{t('settings.general.kiroAutoRefreshDesc', '后台自动更新频率')}</div>
                </div>
                <div className="row-control">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                    {kiroAutoRefreshCustomMode ? (
                      <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                        <input
                          type="number"
                          min={1}
                          max={999}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={kiroAutoRefresh}
                          placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                          onChange={(e) => setKiroAutoRefresh(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(kiroAutoRefresh, 1, 999);
                            setKiroAutoRefresh(normalized);
                            setKiroAutoRefreshCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(kiroAutoRefresh, 1, 999);
                              setKiroAutoRefresh(normalized);
                              setKiroAutoRefreshCustomMode(false);
                            }
                          }}
                        />
                        <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                      </div>
                    ) : (
                      <SettingsRefreshPresetDropdown
                        value={kiroAutoRefresh}
                        isPreset={kiroAutoRefreshIsPreset}
                        setValue={setKiroAutoRefresh}
                        setCustomMode={setKiroAutoRefreshCustomMode}
                      />
                    )}
                  </div>
                </div>
              </div>

              {renderCurrentAccountRefreshRow('kiro')}
              {renderAccountLevelRefreshConfig('kiro')}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.kiroAppPath', 'Kiro 启动路径')}</div>
                  <div className="row-desc">{t('settings.general.kiroAppPathDesc', '留空则使用默认路径')}</div>
                </div>
                <div className="row-control row-control--grow">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                    <input
                      type="text"
                      className="settings-input settings-input--path"
                      value={kiroAppPath}
                      placeholder={t('settings.general.kiroAppPathPlaceholder', '默认路径')}
                      onChange={(e) => setKiroAppPath(e.target.value)}
                    />
                    <button
                      className="btn btn-secondary"
                      onClick={() => handlePickAppPath('kiro')}
                      disabled={isAppPathResetDetecting('kiro')}
                    >
                      {t('settings.general.kiroPathSelect', '选择')}
                    </button>
                    <button
                      className="btn btn-secondary"
                      onClick={() => handleResetAppPath('kiro')}
                      disabled={isAppPathResetDetecting('kiro')}
                    >
                      <RefreshCw size={16} className={isAppPathResetDetecting('kiro') ? 'spin' : undefined} />
                      {isAppPathResetDetecting('kiro')
                        ? t('common.loading', '加载中...')
                        : getResetLabelByTarget('kiro')}
                    </button>
                  </div>
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                  <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('quickSettings.quotaAlert.enable')}
                    checked={kiroQuotaAlertEnabled}
                    onChange={(e) => setKiroQuotaAlertEnabled(e.target.checked)}
                  />
                </div>
              </div>
              {kiroQuotaAlertEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                    <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                  </div>
                  <div className="row-control">
                    {kiroQuotaAlertThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          max={100}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={kiroQuotaAlertThreshold}
                          placeholder={t('quickSettings.inputPercent', '输入百分比')}
                          onChange={(e) => setKiroQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(kiroQuotaAlertThreshold, 0, 100);
                            setKiroQuotaAlertThreshold(normalized);
                            setKiroQuotaAlertThresholdCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(kiroQuotaAlertThreshold, 0, 100);
                              setKiroQuotaAlertThreshold(normalized);
                              setKiroQuotaAlertThresholdCustomMode(false);
                            }
                          }}
                        />
                        <span className="settings-input-unit">%</span>
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={kiroQuotaAlertThreshold}
                        isPreset={kiroQuotaAlertThresholdIsPreset}
                        setValue={setKiroQuotaAlertThreshold}
                        setCustomMode={setKiroQuotaAlertThresholdCustomMode}
                      />
                    )}
                  </div>
                </div>
              )}
            </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'codebuddy'} active={effectiveSelectedPlatformId === 'codebuddy'} keepMounted={isVisitedPlatform('codebuddy')} order={platformSettingsOrder.codebuddy}>
                <div className="settings-group">
                  <div className="settings-row"><PlatformLaunchPathField target="codebuddy_cli" /></div>
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.codebuddyAutoRefresh', 'CodeBuddy 自动刷新配额')}</div>
                  <div className="row-desc">{t('settings.general.codebuddyAutoRefreshDesc', '后台自动更新频率')}</div>
                </div>
                <div className="row-control">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                    {codebuddyAutoRefreshCustomMode ? (
                      <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                        <input
                          type="number"
                          min={1}
                          max={999}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={codebuddyAutoRefresh}
                          placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                          onChange={(e) => setCodebuddyAutoRefresh(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(codebuddyAutoRefresh, 1, 999);
                            if (REFRESH_PRESET_VALUES.includes(normalized)) {
                              setCodebuddyAutoRefreshCustomMode(false);
                            }
                            setCodebuddyAutoRefresh(normalized);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(codebuddyAutoRefresh, 1, 999);
                              setCodebuddyAutoRefreshCustomMode(false);
                              setCodebuddyAutoRefresh(normalized);
                            }
                          }}
                        />
                        <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                      </div>
                    ) : (
                      <SettingsRefreshPresetDropdown
                        value={codebuddyAutoRefresh}
                        isPreset={codebuddyAutoRefreshIsPreset}
                        setValue={setCodebuddyAutoRefresh}
                        setCustomMode={setCodebuddyAutoRefreshCustomMode}
                      />
                    )}
                  </div>
                </div>
              </div>

              {renderCurrentAccountRefreshRow('codebuddy')}
              {renderAccountLevelRefreshConfig('codebuddy')}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t('settings.general.codebuddyShareSessionsOnSwitch')}
                  </div>
                  <div className="row-desc">
                    {t('settings.general.codebuddyShareSessionsOnSwitchDesc')}
                  </div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('settings.general.codebuddyShareSessionsOnSwitch')}
                    checked={codebuddyShareSessionsOnSwitch}
                    onChange={(event) => setCodebuddyShareSessionsOnSwitch(event.target.checked)}
                  />
                </div>
              </div>

              <div className="settings-row"><PlatformLaunchPathField target="codebuddy" /></div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                  <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('quickSettings.quotaAlert.enable')}
                    checked={codebuddyQuotaAlertEnabled}
                    onChange={(e) => setCodebuddyQuotaAlertEnabled(e.target.checked)}
                  />
                </div>
              </div>
              {codebuddyQuotaAlertEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                    <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                  </div>
                  <div className="row-control">
                    {codebuddyQuotaAlertThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          max={100}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={codebuddyQuotaAlertThreshold}
                          placeholder={t('quickSettings.inputPercent', '输入百分比')}
                          onChange={(e) => setCodebuddyQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(codebuddyQuotaAlertThreshold, 0, 100);
                            if (THRESHOLD_PRESET_VALUES.includes(normalized)) {
                              setCodebuddyQuotaAlertThresholdCustomMode(false);
                            }
                            setCodebuddyQuotaAlertThreshold(normalized);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(codebuddyQuotaAlertThreshold, 0, 100);
                              setCodebuddyQuotaAlertThresholdCustomMode(false);
                              setCodebuddyQuotaAlertThreshold(normalized);
                            }
                          }}
                        />
                        <span className="settings-input-unit">%</span>
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={codebuddyQuotaAlertThreshold}
                        isPreset={codebuddyQuotaAlertThresholdIsPreset}
                        setValue={setCodebuddyQuotaAlertThreshold}
                        setCustomMode={setCodebuddyQuotaAlertThresholdCustomMode}
                      />
                    )}
                  </div>
                </div>
              )}
            </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'codebuddy_cli'} active={effectiveSelectedPlatformId === 'codebuddy_cli'} keepMounted={isVisitedPlatform('codebuddy_cli')} order={platformSettingsOrder.codebuddy_cli}>
                <div className="settings-group"><CodebuddyCliSettings /></div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'codebuddy_cn'} active={effectiveSelectedPlatformId === 'codebuddy_cn'} keepMounted={isVisitedPlatform('codebuddy_cn')} order={platformSettingsOrder.codebuddy_cn}>
                <div className="settings-group">
                  <div className="settings-row"><PlatformLaunchPathField target="codebuddy_cli" /></div>
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.codebuddyCnAutoRefresh', 'WorkBuddy Code CN 自动刷新配额')}</div>
                      <div className="row-desc">{t('settings.general.codebuddyCnAutoRefreshDesc', '后台自动更新频率')}</div>
                    </div>
                    <div className="row-control">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                        {codebuddyCnAutoRefreshCustomMode ? (
                          <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                            <input
                              type="number"
                              min={1}
                              max={999}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={codebuddyCnAutoRefresh}
                              placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                              onChange={(e) => setCodebuddyCnAutoRefresh(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(codebuddyCnAutoRefresh, 1, 999);
                                if (REFRESH_PRESET_VALUES.includes(normalized)) {
                                  setCodebuddyCnAutoRefreshCustomMode(false);
                                }
                                setCodebuddyCnAutoRefresh(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(codebuddyCnAutoRefresh, 1, 999);
                                  setCodebuddyCnAutoRefreshCustomMode(false);
                                  setCodebuddyCnAutoRefresh(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                          </div>
                        ) : (
                          <SettingsRefreshPresetDropdown
                            value={codebuddyCnAutoRefresh}
                            isPreset={codebuddyCnAutoRefreshIsPreset}
                            setValue={setCodebuddyCnAutoRefresh}
                            setCustomMode={setCodebuddyCnAutoRefreshCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  </div>

                  {renderCurrentAccountRefreshRow('codebuddy_cn')}
                  {renderAccountLevelRefreshConfig('codebuddy_cn')}
                  {renderSessionSharingRow(
                    'WorkBuddy Code CN',
                    codebuddyCnShareSessionsOnSwitch,
                    setCodebuddyCnShareSessionsOnSwitch,
                    true,
                  )}

                  <div className="settings-row"><PlatformLaunchPathField target="codebuddy_cn" /></div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                      <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('quickSettings.quotaAlert.enable')}
                        checked={codebuddyCnQuotaAlertEnabled}
                        onChange={(e) => setCodebuddyCnQuotaAlertEnabled(e.target.checked)}
                      />
                    </div>
                  </div>
                  {codebuddyCnQuotaAlertEnabled && (
                    <div className="settings-row anim-fade-up">
                      <div className="row-label">
                        <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                        <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                      </div>
                      <div className="row-control">
                        {codebuddyCnQuotaAlertThresholdCustomMode ? (
                          <div className="settings-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={codebuddyCnQuotaAlertThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) => setCodebuddyCnQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(codebuddyCnQuotaAlertThreshold, 0, 100);
                                if (THRESHOLD_PRESET_VALUES.includes(normalized)) {
                                  setCodebuddyCnQuotaAlertThresholdCustomMode(false);
                                }
                                setCodebuddyCnQuotaAlertThreshold(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(codebuddyCnQuotaAlertThreshold, 0, 100);
                                  setCodebuddyCnQuotaAlertThresholdCustomMode(false);
                                  setCodebuddyCnQuotaAlertThreshold(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">%</span>
                          </div>
                        ) : (
                          <SettingsThresholdPresetDropdown
                            value={codebuddyCnQuotaAlertThreshold}
                            isPreset={codebuddyCnQuotaAlertThresholdIsPreset}
                            setValue={setCodebuddyCnQuotaAlertThreshold}
                            setCustomMode={setCodebuddyCnQuotaAlertThresholdCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'qoder'} active={effectiveSelectedPlatformId === 'qoder'} keepMounted={isVisitedPlatform('qoder')} order={platformSettingsOrder.qoder}>
                <div className="settings-group">
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.qoderAutoRefresh', 'Qoder 自动刷新配额')}</div>
                      <div className="row-desc">{t('settings.general.qoderAutoRefreshDesc', '后台自动更新频率')}</div>
                    </div>
                    <div className="row-control">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                        {qoderAutoRefreshCustomMode ? (
                          <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                            <input
                              type="number"
                              min={1}
                              max={999}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={qoderAutoRefresh}
                              placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                              onChange={(e) => setQoderAutoRefresh(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(qoderAutoRefresh, 1, 999);
                                if (REFRESH_PRESET_VALUES.includes(normalized)) {
                                  setQoderAutoRefreshCustomMode(false);
                                }
                                setQoderAutoRefresh(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(qoderAutoRefresh, 1, 999);
                                  setQoderAutoRefreshCustomMode(false);
                                  setQoderAutoRefresh(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                          </div>
                        ) : (
                          <SettingsRefreshPresetDropdown
                            value={qoderAutoRefresh}
                            isPreset={qoderAutoRefreshIsPreset}
                            setValue={setQoderAutoRefresh}
                            setCustomMode={setQoderAutoRefreshCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  </div>

                  {renderCurrentAccountRefreshRow('qoder')}
                  {renderAccountLevelRefreshConfig('qoder')}

                  <QoderLaunchPathFields region="global" settingsRows />

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                      <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('quickSettings.quotaAlert.enable')}
                        checked={qoderQuotaAlertEnabled}
                        onChange={(e) => setQoderQuotaAlertEnabled(e.target.checked)}
                      />
                    </div>
                  </div>
                  {qoderQuotaAlertEnabled && (
                    <div className="settings-row anim-fade-up">
                      <div className="row-label">
                        <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                        <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                      </div>
                      <div className="row-control">
                        {qoderQuotaAlertThresholdCustomMode ? (
                          <div className="settings-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={qoderQuotaAlertThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) => setQoderQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(qoderQuotaAlertThreshold, 0, 100);
                                if (THRESHOLD_PRESET_VALUES.includes(normalized)) {
                                  setQoderQuotaAlertThresholdCustomMode(false);
                                }
                                setQoderQuotaAlertThreshold(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(qoderQuotaAlertThreshold, 0, 100);
                                  setQoderQuotaAlertThresholdCustomMode(false);
                                  setQoderQuotaAlertThreshold(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">%</span>
                          </div>
                        ) : (
                          <SettingsThresholdPresetDropdown
                            value={qoderQuotaAlertThreshold}
                            isPreset={qoderQuotaAlertThresholdIsPreset}
                            setValue={setQoderQuotaAlertThreshold}
                            setCustomMode={setQoderQuotaAlertThresholdCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'qoder_cn'} active={effectiveSelectedPlatformId === 'qoder_cn'} keepMounted={isVisitedPlatform('qoder_cn')} order={platformSettingsOrder.qoder_cn}>
                <div className="settings-group">
                  {renderPlatformAutoRefreshRow({
                    title: t('settings.general.qoderCnAutoRefresh', 'Qoder CN 自动刷新配额'),
                    description: t('settings.general.qoderAutoRefreshDesc', '后台自动更新频率'),
                    value: qoderCnAutoRefresh,
                    setValue: setQoderCnAutoRefresh,
                    customMode: qoderCnAutoRefreshCustomMode,
                    setCustomMode: setQoderCnAutoRefreshCustomMode,
                    isPreset: qoderCnAutoRefreshIsPreset,
                  })}
                  {renderCurrentAccountRefreshRow('qoder_cn')}
                  {renderAccountLevelRefreshConfig('qoder_cn')}
                  {renderPlatformQuotaAlertRows({
                    enabled: qoderCnQuotaAlertEnabled,
                    setEnabled: setQoderCnQuotaAlertEnabled,
                    threshold: qoderCnQuotaAlertThreshold,
                    setThreshold: setQoderCnQuotaAlertThreshold,
                    customMode: qoderCnQuotaAlertThresholdCustomMode,
                    setCustomMode: setQoderCnQuotaAlertThresholdCustomMode,
                    isPreset: qoderCnQuotaAlertThresholdIsPreset,
                  })}
                  <QoderLaunchPathFields region="cn" settingsRows />
                </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'zcode'} active={effectiveSelectedPlatformId === 'zcode'} keepMounted={isVisitedPlatform('zcode')} order={platformSettingsOrder.zcode}>
                <div className="settings-group">
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.zcodeAutoRefresh', 'ZCode 自动刷新配额')}</div>
                      <div className="row-desc">{t('settings.general.zcodeAutoRefreshDesc', '后台自动更新频率')}</div>
                    </div>
                    <div className="row-control">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                        {zcodeAutoRefreshCustomMode ? (
                          <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                            <input
                              type="number"
                              min={1}
                              max={999}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={zcodeAutoRefresh}
                              placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                              onChange={(event) => setZcodeAutoRefresh(sanitizeNumberInput(event.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(zcodeAutoRefresh, 1, 999);
                                if (REFRESH_PRESET_VALUES.includes(normalized)) {
                                  setZcodeAutoRefreshCustomMode(false);
                                }
                                setZcodeAutoRefresh(normalized);
                              }}
                              onKeyDown={(event) => {
                                if (event.key === 'Enter') {
                                  event.preventDefault();
                                  const normalized = normalizeNumberInput(zcodeAutoRefresh, 1, 999);
                                  setZcodeAutoRefreshCustomMode(false);
                                  setZcodeAutoRefresh(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                          </div>
                        ) : (
                          <SettingsRefreshPresetDropdown
                            value={zcodeAutoRefresh}
                            isPreset={zcodeAutoRefreshIsPreset}
                            setValue={setZcodeAutoRefresh}
                            setCustomMode={setZcodeAutoRefreshCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  </div>

                  {renderCurrentAccountRefreshRow('zcode')}
                  {renderAccountLevelRefreshConfig('zcode')}

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.zcodeAppPath', 'ZCode 启动路径')}</div>
                      <div className="row-desc">{t('settings.general.zcodeAppPathDesc', '留空则使用默认路径')}</div>
                    </div>
                    <div className="row-control row-control--grow">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                        <input
                          type="text"
                          className="settings-input settings-input--path"
                          value={zcodeAppPath}
                          placeholder={t('settings.general.codexAppPathPlaceholder', '默认路径')}
                          onChange={(event) => setZcodeAppPath(event.target.value)}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => setZcodeAppPath('')}
                          disabled={isAppPathResetDetecting('zcode') || !zcodeAppPath.trim()}
                        >
                          {t('common.clear', '清除')}
                        </button>
                        <button
                          className="btn btn-secondary"
                          onClick={() => handlePickAppPath('zcode')}
                          disabled={isAppPathResetDetecting('zcode')}
                        >
                          {t('settings.general.codexPathSelect', '选择')}
                        </button>
                        <button
                          className="btn btn-secondary"
                          onClick={() => handleResetAppPath('zcode')}
                          disabled={isAppPathResetDetecting('zcode')}
                        >
                          <RefreshCw size={16} className={isAppPathResetDetecting('zcode') ? 'spin' : undefined} />
                          {isAppPathResetDetecting('zcode')
                            ? t('common.loading', '加载中...')
                            : getResetLabelByTarget('zcode')}
                        </button>
                      </div>
                    </div>
                  </div>
                </div>
              </PlatformSettingsSection>

              <SettingsT3codePlatformPanel {...panelProps} active={effectiveSelectedPlatformId === 't3code'} keepMounted={isVisitedPlatform('t3code')} />
              <SettingsOrcaPlatformPanel {...panelProps} active={effectiveSelectedPlatformId === 'orca'} keepMounted={isVisitedPlatform('orca')} />

              <PlatformSettingsSection platformId={'trae'} active={effectiveSelectedPlatformId === 'trae'} keepMounted={isVisitedPlatform('trae')} order={platformSettingsOrder.trae}>
                <div className="settings-group">
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.traeAutoRefresh', 'Trae 自动刷新配额')}</div>
                      <div className="row-desc">{t('settings.general.traeAutoRefreshDesc', '后台自动更新频率')}</div>
                    </div>
                    <div className="row-control">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                        {traeAutoRefreshCustomMode ? (
                          <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                            <input
                              type="number"
                              min={1}
                              max={999}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={traeAutoRefresh}
                              placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                              onChange={(e) => setTraeAutoRefresh(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(traeAutoRefresh, 1, 999);
                                if (REFRESH_PRESET_VALUES.includes(normalized)) {
                                  setTraeAutoRefreshCustomMode(false);
                                }
                                setTraeAutoRefresh(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(traeAutoRefresh, 1, 999);
                                  setTraeAutoRefreshCustomMode(false);
                                  setTraeAutoRefresh(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                          </div>
                        ) : (
                          <SettingsRefreshPresetDropdown
                            value={traeAutoRefresh}
                            isPreset={traeAutoRefreshIsPreset}
                            setValue={setTraeAutoRefresh}
                            setCustomMode={setTraeAutoRefreshCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  </div>

                  {renderCurrentAccountRefreshRow('trae')}
                  {renderAccountLevelRefreshConfig('trae')}

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.traeAppPath', 'Trae 启动路径')}</div>
                      <div className="row-desc">{t('settings.general.traeAppPathDesc', '留空则使用默认路径')}</div>
                    </div>
                    <div className="row-control row-control--grow settings-claude-launch-control">
                      <div className="settings-claude-launch-row">
                        <input
                          type="text"
                          className="settings-input settings-input--path"
                          value={traeAppPath}
                          placeholder={t('settings.general.traeAppPathPlaceholder', '默认路径')}
                          onChange={(e) => setTraeAppPath(e.target.value)}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => handlePickAppPath('trae')}
                          disabled={isAppPathResetDetecting('trae')}
                        >
                          {t('settings.general.traePathSelect', '选择')}
                        </button>
                        <button
                          className="btn btn-secondary"
                          onClick={() => handleResetAppPath('trae')}
                          disabled={isAppPathResetDetecting('trae')}
                        >
                          <RefreshCw size={16} className={isAppPathResetDetecting('trae') ? 'spin' : undefined} />
                          {isAppPathResetDetecting('trae')
                            ? t('common.loading', '加载中...')
                            : getResetLabelByTarget('trae')}
                        </button>
                      </div>
                      {isWindows && traeLaunchCandidatesTarget === 'trae' && traeLaunchCandidates.length > 0 ? (
                        <div className="settings-claude-candidate-list">
                          {traeLaunchCandidates.map((candidate) => (
                            <button
                              key={`${candidate.target_type}:${candidate.target}`}
                              type="button"
                              className={`settings-claude-candidate-item${
                                traeAppPath.trim() === candidate.target ? ' selected' : ''
                              }`}
                              onClick={() => handleSelectTraeLaunchCandidate('trae', candidate)}
                            >
                              <div className="settings-claude-candidate-main">
                                <span>{candidate.label || 'Trae'}</span>
                                <span className="settings-claude-candidate-badge">EXE</span>
                              </div>
                              <div className="settings-claude-candidate-target">
                                {candidate.target}
                              </div>
                            </button>
                          ))}
                        </div>
                      ) : null}
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                      <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('quickSettings.quotaAlert.enable')}
                        checked={traeQuotaAlertEnabled}
                        onChange={(e) => setTraeQuotaAlertEnabled(e.target.checked)}
                      />
                    </div>
                  </div>
                  {traeQuotaAlertEnabled && (
                    <div className="settings-row anim-fade-up">
                      <div className="row-label">
                        <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                        <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                      </div>
                      <div className="row-control">
                        {traeQuotaAlertThresholdCustomMode ? (
                          <div className="settings-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={traeQuotaAlertThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) => setTraeQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(traeQuotaAlertThreshold, 0, 100);
                                if (THRESHOLD_PRESET_VALUES.includes(normalized)) {
                                  setTraeQuotaAlertThresholdCustomMode(false);
                                }
                                setTraeQuotaAlertThreshold(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(traeQuotaAlertThreshold, 0, 100);
                                  setTraeQuotaAlertThresholdCustomMode(false);
                                  setTraeQuotaAlertThreshold(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">%</span>
                          </div>
                        ) : (
                          <SettingsThresholdPresetDropdown
                            value={traeQuotaAlertThreshold}
                            isPreset={traeQuotaAlertThresholdIsPreset}
                            setValue={setTraeQuotaAlertThreshold}
                            setCustomMode={setTraeQuotaAlertThresholdCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </PlatformSettingsSection>

              {renderTraeVariantSettingsGroup({
                target: 'trae_solo',
                active: effectiveSelectedPlatformId === 'trae',
                keepMounted: isVisitedPlatform('trae'),
                order: platformSettingsOrder.trae_solo,
                appPathTitleKey: 'settings.general.traeSoloAppPath',
                appPathTitleDefault: 'TraeWork 启动路径',
                autoRefresh: traeSoloAutoRefresh,
                setAutoRefresh: setTraeSoloAutoRefresh,
                autoRefreshCustomMode: traeSoloAutoRefreshCustomMode,
                setAutoRefreshCustomMode: setTraeSoloAutoRefreshCustomMode,
                autoRefreshIsPreset: traeSoloAutoRefreshIsPreset,
                quotaAlertEnabled: traeSoloQuotaAlertEnabled,
                setQuotaAlertEnabled: setTraeSoloQuotaAlertEnabled,
                quotaAlertThreshold: traeSoloQuotaAlertThreshold,
                setQuotaAlertThreshold: setTraeSoloQuotaAlertThreshold,
                quotaAlertThresholdCustomMode: traeSoloQuotaAlertThresholdCustomMode,
                setQuotaAlertThresholdCustomMode: setTraeSoloQuotaAlertThresholdCustomMode,
                quotaAlertThresholdIsPreset: traeSoloQuotaAlertThresholdIsPreset,
              })}

              {renderTraeVariantSettingsGroup({
                target: 'trae_cn',
                active: effectiveSelectedPlatformId === 'trae',
                keepMounted: isVisitedPlatform('trae'),
                order: platformSettingsOrder.trae_cn,
                appPathTitleKey: 'settings.general.traeCnAppPath',
                appPathTitleDefault: 'Trae CN 启动路径',
                autoRefresh: traeCnAutoRefresh,
                setAutoRefresh: setTraeCnAutoRefresh,
                autoRefreshCustomMode: traeCnAutoRefreshCustomMode,
                setAutoRefreshCustomMode: setTraeCnAutoRefreshCustomMode,
                autoRefreshIsPreset: traeCnAutoRefreshIsPreset,
                quotaAlertEnabled: traeCnQuotaAlertEnabled,
                setQuotaAlertEnabled: setTraeCnQuotaAlertEnabled,
                quotaAlertThreshold: traeCnQuotaAlertThreshold,
                setQuotaAlertThreshold: setTraeCnQuotaAlertThreshold,
                quotaAlertThresholdCustomMode: traeCnQuotaAlertThresholdCustomMode,
                setQuotaAlertThresholdCustomMode: setTraeCnQuotaAlertThresholdCustomMode,
                quotaAlertThresholdIsPreset: traeCnQuotaAlertThresholdIsPreset,
              })}

              {renderTraeVariantSettingsGroup({
                target: 'trae_solo_cn',
                active: effectiveSelectedPlatformId === 'trae',
                keepMounted: isVisitedPlatform('trae'),
                order: platformSettingsOrder.trae_solo_cn,
                appPathTitleKey: 'settings.general.traeSoloCnAppPath',
                appPathTitleDefault: 'TraeWork CN 启动路径',
                autoRefresh: traeSoloCnAutoRefresh,
                setAutoRefresh: setTraeSoloCnAutoRefresh,
                autoRefreshCustomMode: traeSoloCnAutoRefreshCustomMode,
                setAutoRefreshCustomMode: setTraeSoloCnAutoRefreshCustomMode,
                autoRefreshIsPreset: traeSoloCnAutoRefreshIsPreset,
                quotaAlertEnabled: traeSoloCnQuotaAlertEnabled,
                setQuotaAlertEnabled: setTraeSoloCnQuotaAlertEnabled,
                quotaAlertThreshold: traeSoloCnQuotaAlertThreshold,
                setQuotaAlertThreshold: setTraeSoloCnQuotaAlertThreshold,
                quotaAlertThresholdCustomMode: traeSoloCnQuotaAlertThresholdCustomMode,
                setQuotaAlertThresholdCustomMode: setTraeSoloCnQuotaAlertThresholdCustomMode,
                quotaAlertThresholdIsPreset: traeSoloCnQuotaAlertThresholdIsPreset,
              })}

              {(['workbuddy', 'workbuddy_ai'] as const).map((platform) => {
                const international = platform === 'workbuddy_ai';
                const setAutoRefresh = international ? props.setWorkbuddyAiAutoRefresh : props.setWorkbuddyAutoRefresh;
                const setAutoRefreshCustomMode = international ? props.setWorkbuddyAiAutoRefreshCustomMode : props.setWorkbuddyAutoRefreshCustomMode;
                const setQuotaAlertEnabled = international ? props.setWorkbuddyAiQuotaAlertEnabled : props.setWorkbuddyQuotaAlertEnabled;
                const setQuotaAlertThreshold = international ? props.setWorkbuddyAiQuotaAlertThreshold : props.setWorkbuddyQuotaAlertThreshold;
                const setQuotaAlertThresholdCustomMode = international ? props.setWorkbuddyAiQuotaAlertThresholdCustomMode : props.setWorkbuddyQuotaAlertThresholdCustomMode;
                const autoRefresh = international ? props.workbuddyAiAutoRefresh : props.workbuddyAutoRefresh;
                const autoRefreshCustomMode = international ? props.workbuddyAiAutoRefreshCustomMode : props.workbuddyAutoRefreshCustomMode;
                const autoRefreshIsPreset = international ? props.workbuddyAiAutoRefreshIsPreset : props.workbuddyAutoRefreshIsPreset;
                const quotaAlertEnabled = international ? props.workbuddyAiQuotaAlertEnabled : props.workbuddyQuotaAlertEnabled;
                const quotaAlertThreshold = international ? props.workbuddyAiQuotaAlertThreshold : props.workbuddyQuotaAlertThreshold;
                const quotaAlertThresholdCustomMode = international ? props.workbuddyAiQuotaAlertThresholdCustomMode : props.workbuddyQuotaAlertThresholdCustomMode;
                const quotaAlertThresholdIsPreset = international ? props.workbuddyAiQuotaAlertThresholdIsPreset : props.workbuddyQuotaAlertThresholdIsPreset;
                return (
                  <PlatformSettingsSection key={platform} platformId={platform} active={effectiveSelectedPlatformId === platform} keepMounted={isVisitedPlatform(platform)} order={platformSettingsOrder[platform]}>
                    <div className="settings-group">
                      <div className="settings-row">
                        <div className="row-label">
                          <div className="row-title">{international ? t('quickSettings.refreshInterval') : t('settings.general.workbuddyAutoRefresh')}</div>
                          <div className="row-desc">{t('settings.general.workbuddyAutoRefreshDesc', '后台自动更新频率')}</div>
                        </div>
                        <div className="row-control">
                          <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                            {autoRefreshCustomMode ? (
                              <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                                <input
                                  type="number"
                                  min={1}
                                  max={WORKBUDDY_REFRESH_MAX_MINUTES}
                                  className="settings-select settings-select--input-mode settings-select--with-unit"
                                  value={autoRefresh}
                                  placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                                  onChange={(e) => setAutoRefresh(sanitizeNumberInput(e.target.value))}
                                  onBlur={() => {
                                    const normalized = normalizeNumberInput(autoRefresh, 1, WORKBUDDY_REFRESH_MAX_MINUTES);
                                    if (REFRESH_PRESET_VALUES.includes(normalized)) {
                                      setAutoRefreshCustomMode(false);
                                    }
                                    setAutoRefresh(normalized);
                                  }}
                                  onKeyDown={(e) => {
                                    if (e.key === 'Enter') {
                                      e.preventDefault();
                                      const normalized = normalizeNumberInput(autoRefresh, 1, WORKBUDDY_REFRESH_MAX_MINUTES);
                                      setAutoRefreshCustomMode(false);
                                      setAutoRefresh(normalized);
                                    }
                                  }}
                                />
                                <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                              </div>
                            ) : (
                              <SettingsRefreshPresetDropdown
                                value={autoRefresh}
                                isPreset={autoRefreshIsPreset}
                                setValue={setAutoRefresh}
                                setCustomMode={setAutoRefreshCustomMode}
                              />
                            )}
                          </div>
                        </div>
                      </div>

                      {renderCurrentAccountRefreshRow(platform)}
                      {renderAccountLevelRefreshConfig(platform)}

                      {renderWorkbuddySessionSharing(international)}

                      {international ? (
                        <div className="settings-row"><LaunchPathSettingsButton app="workbuddy_ai" /></div>
                      ) : (
                        <div className="settings-row">
                          <div className="row-label">
                            <div className="row-title">{t('settings.general.workbuddyAppPath')}</div>
                            <div className="row-desc">{t('settings.general.workbuddyAppPathDesc', '留空则使用默认路径')}</div>
                          </div>
                          <div className="row-control row-control--grow">
                            <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                              <input
                                type="text"
                                className="settings-input settings-input--path"
                                value={workbuddyAppPath}
                                placeholder={t('settings.general.workbuddyAppPathPlaceholder', '默认路径')}
                                onChange={(e) => setWorkbuddyAppPath(e.target.value)}
                              />
                              <button
                                className="btn btn-secondary"
                                onClick={() => handlePickAppPath('workbuddy')}
                                disabled={isAppPathResetDetecting('workbuddy')}
                              >
                                {t('settings.general.workbuddyPathSelect', '选择')}
                              </button>
                              <button
                                className="btn btn-secondary"
                                onClick={() => handleResetAppPath('workbuddy')}
                                disabled={isAppPathResetDetecting('workbuddy')}
                              >
                                <RefreshCw size={16} className={isAppPathResetDetecting('workbuddy') ? 'spin' : undefined} />
                                {isAppPathResetDetecting('workbuddy')
                                  ? t('common.loading', '加载中...')
                                  : getResetLabelByTarget('workbuddy')}
                              </button>
                            </div>
                          </div>
                        </div>
                      )}

                      <div className="settings-row">
                        <div className="row-label">
                          <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                          <div className="row-desc">{international ? t('settings.general.workbuddyAiCreditAlert') : t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                        </div>
                        <div className="row-control">
                          <Switch
                            aria-label={t('quickSettings.quotaAlert.enable')}
                            checked={quotaAlertEnabled}
                            onChange={(e) => setQuotaAlertEnabled(e.target.checked)}
                          />
                        </div>
                      </div>
                      {quotaAlertEnabled && (
                        <div className="settings-row anim-fade-up">
                          <div className="row-label">
                            <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                            <div className="row-desc">{international ? t('settings.general.workbuddyAiCreditThreshold') : t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                          </div>
                          <div className="row-control">
                            {quotaAlertThresholdCustomMode ? (
                              <div className="settings-inline-input">
                                <input
                                  type="number"
                                  min={0}
                                  max={100}
                                  className="settings-select settings-select--input-mode settings-select--with-unit"
                                  value={quotaAlertThreshold}
                                  placeholder={t('quickSettings.inputPercent', '输入百分比')}
                                  onChange={(e) => setQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                                  onBlur={() => {
                                    const normalized = normalizeNumberInput(quotaAlertThreshold, 0, 100);
                                    if (THRESHOLD_PRESET_VALUES.includes(normalized)) {
                                      setQuotaAlertThresholdCustomMode(false);
                                    }
                                    setQuotaAlertThreshold(normalized);
                                  }}
                                  onKeyDown={(e) => {
                                    if (e.key === 'Enter') {
                                      e.preventDefault();
                                      const normalized = normalizeNumberInput(quotaAlertThreshold, 0, 100);
                                      setQuotaAlertThresholdCustomMode(false);
                                      setQuotaAlertThreshold(normalized);
                                    }
                                  }}
                                />
                                <span className="settings-input-unit">%</span>
                              </div>
                            ) : (
                              <SettingsThresholdPresetDropdown
                                value={quotaAlertThreshold}
                                isPreset={quotaAlertThresholdIsPreset}
                                setValue={setQuotaAlertThreshold}
                                setCustomMode={setQuotaAlertThresholdCustomMode}
                              />
                            )}
                          </div>
                        </div>
                      )}
                    </div>
                  </PlatformSettingsSection>
                );
              })}

              <PlatformSettingsSection platformId={'minimaxcode'} active={effectiveSelectedPlatformId === 'minimaxcode'} keepMounted={isVisitedPlatform('minimaxcode')} order={platformSettingsOrder.minimaxcode}>
                <div className="settings-group">
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.minimaxCodeAutoRefresh', 'MiniMax Code 自动刷新配额')}</div>
                      <div className="row-desc">{t('settings.general.minimaxCodeAutoRefreshDesc', '后台自动更新频率')}</div>
                    </div>
                    <div className="row-control">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                        {minimaxCodeAutoRefreshCustomMode ? (
                          <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                            <input
                              type="number"
                              min={1}
                              max={999}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={minimaxCodeAutoRefresh}
                              placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                              onChange={(e) => setMinimaxCodeAutoRefresh(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(minimaxCodeAutoRefresh, 1, 999);
                                if (REFRESH_PRESET_VALUES.includes(normalized)) {
                                  setMinimaxCodeAutoRefreshCustomMode(false);
                                }
                                setMinimaxCodeAutoRefresh(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(minimaxCodeAutoRefresh, 1, 999);
                                  setMinimaxCodeAutoRefreshCustomMode(false);
                                  setMinimaxCodeAutoRefresh(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                          </div>
                        ) : (
                          <SettingsRefreshPresetDropdown
                            value={minimaxCodeAutoRefresh}
                            isPreset={minimaxCodeAutoRefreshIsPreset}
                            setValue={setMinimaxCodeAutoRefresh}
                            setCustomMode={setMinimaxCodeAutoRefreshCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  </div>

                  {renderCurrentAccountRefreshRow('minimaxcode')}
                  {renderAccountLevelRefreshConfig('minimaxcode')}

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.minimaxCodeAppPath', 'MiniMax Code 启动路径')}</div>
                      <div className="row-desc">{t('settings.general.minimaxCodeAppPathDesc', '留空则使用默认路径')}</div>
                    </div>
                    <div className="row-control row-control--grow">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                        <input
                          type="text"
                          className="settings-input settings-input--path"
                          value={minimaxCodeAppPath}
                          placeholder={t('settings.general.minimaxCodeAppPathPlaceholder', '默认路径')}
                          onChange={(e) => setMinimaxCodeAppPath(e.target.value)}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => handlePickAppPath('minimaxcode')}
                          disabled={isAppPathResetDetecting('minimaxcode')}
                        >
                          {t('settings.general.minimaxCodePathSelect', '选择')}
                        </button>
                        <button
                          className="btn btn-secondary"
                          onClick={() => handleResetAppPath('minimaxcode')}
                          disabled={isAppPathResetDetecting('minimaxcode')}
                        >
                          <RefreshCw size={16} className={isAppPathResetDetecting('minimaxcode') ? 'spin' : undefined} />
                          {isAppPathResetDetecting('minimaxcode')
                            ? t('common.loading', '加载中...')
                            : getResetLabelByTarget('minimaxcode')}
                        </button>
                      </div>
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                      <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('quickSettings.quotaAlert.enable')}
                        checked={minimaxCodeQuotaAlertEnabled}
                        onChange={(e) => setMinimaxCodeQuotaAlertEnabled(e.target.checked)}
                      />
                    </div>
                  </div>
                  {minimaxCodeQuotaAlertEnabled && (
                    <div className="settings-row anim-fade-up">
                      <div className="row-label">
                        <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                        <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                      </div>
                      <div className="row-control">
                        {minimaxCodeQuotaAlertThresholdCustomMode ? (
                          <div className="settings-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={minimaxCodeQuotaAlertThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) => setMinimaxCodeQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(minimaxCodeQuotaAlertThreshold, 0, 100);
                                if (THRESHOLD_PRESET_VALUES.includes(normalized)) {
                                  setMinimaxCodeQuotaAlertThresholdCustomMode(false);
                                }
                                setMinimaxCodeQuotaAlertThreshold(normalized);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(minimaxCodeQuotaAlertThreshold, 0, 100);
                                  setMinimaxCodeQuotaAlertThresholdCustomMode(false);
                                  setMinimaxCodeQuotaAlertThreshold(normalized);
                                }
                              }}
                            />
                            <span className="settings-input-unit">%</span>
                          </div>
                        ) : (
                          <SettingsThresholdPresetDropdown
                            value={minimaxCodeQuotaAlertThreshold}
                            isPreset={minimaxCodeQuotaAlertThresholdIsPreset}
                            setValue={setMinimaxCodeQuotaAlertThreshold}
                            setCustomMode={setMinimaxCodeQuotaAlertThresholdCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId="gemini_desktop" active={effectiveSelectedPlatformId === 'gemini_desktop'} keepMounted={isVisitedPlatform('gemini_desktop')} order={platformSettingsOrder.gemini_desktop}>
                <div className="settings-group"><GeminiDesktopSettingsPanel variant="general" /></div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'zed'} active={effectiveSelectedPlatformId === 'zed'} keepMounted={isVisitedPlatform('zed')} order={platformSettingsOrder.zed}>
                <div className="settings-group">
                  <GeneralPlatformProxySettings platform="zed" />
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.zedAutoRefresh', 'Zed 自动刷新配额')}</div>
                      <div className="row-desc">{t('settings.general.zedAutoRefreshDesc', '后台自动更新频率')}</div>
                    </div>
                    <div className="row-control">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                        {zedAutoRefreshCustomMode ? (
                          <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                            <input
                              type="number"
                              min={1}
                              max={999}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={zedAutoRefresh}
                              placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                              onChange={(e) => setZedAutoRefresh(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(zedAutoRefresh, 1, 999);
                                setZedAutoRefresh(normalized);
                                setZedAutoRefreshCustomMode(false);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(zedAutoRefresh, 1, 999);
                                  setZedAutoRefresh(normalized);
                                  setZedAutoRefreshCustomMode(false);
                                }
                              }}
                            />
                            <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                          </div>
                        ) : (
                          <SettingsRefreshPresetDropdown
                            value={zedAutoRefresh}
                            isPreset={zedAutoRefreshIsPreset}
                            setValue={setZedAutoRefresh}
                            setCustomMode={setZedAutoRefreshCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  </div>

                  {renderCurrentAccountRefreshRow('zed')}
                  {renderAccountLevelRefreshConfig('zed')}

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('settings.general.zedAppPath', 'Zed 启动路径')}</div>
                      <div className="row-desc">{t('settings.general.zedAppPathDesc', '留空则使用默认路径')}</div>
                    </div>
                    <div className="row-control row-control--grow">
                      <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                        <input
                          type="text"
                          className="settings-input settings-input--path"
                          value={zedAppPath}
                          placeholder={t('settings.general.zedAppPathPlaceholder', '默认路径')}
                          onChange={(e) => setZedAppPath(e.target.value)}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => handlePickAppPath('zed')}
                          disabled={isAppPathResetDetecting('zed')}
                        >
                          {t('settings.general.zedPathSelect', '选择')}
                        </button>
                        <button
                          className="btn btn-secondary"
                          onClick={() => handleResetAppPath('zed')}
                          disabled={isAppPathResetDetecting('zed')}
                        >
                          <RefreshCw size={16} className={isAppPathResetDetecting('zed') ? 'spin' : undefined} />
                          {isAppPathResetDetecting('zed')
                            ? t('common.loading', '加载中...')
                            : getResetLabelByTarget('zed')}
                        </button>
                      </div>
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                      <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('quickSettings.quotaAlert.enable')}
                        checked={zedQuotaAlertEnabled}
                        onChange={(e) => setZedQuotaAlertEnabled(e.target.checked)}
                      />
                    </div>
                  </div>
                  {zedQuotaAlertEnabled && (
                    <div className="settings-row anim-fade-up">
                      <div className="row-label">
                        <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                        <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                      </div>
                      <div className="row-control">
                        {zedQuotaAlertThresholdCustomMode ? (
                          <div className="settings-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="settings-select settings-select--input-mode settings-select--with-unit"
                              value={zedQuotaAlertThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) => setZedQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                              onBlur={() => {
                                const normalized = normalizeNumberInput(zedQuotaAlertThreshold, 0, 100);
                                setZedQuotaAlertThreshold(normalized);
                                setZedQuotaAlertThresholdCustomMode(false);
                              }}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  const normalized = normalizeNumberInput(zedQuotaAlertThreshold, 0, 100);
                                  setZedQuotaAlertThreshold(normalized);
                                  setZedQuotaAlertThresholdCustomMode(false);
                                }
                              }}
                            />
                            <span className="settings-input-unit">%</span>
                          </div>
                        ) : (
                          <SettingsThresholdPresetDropdown
                            value={zedQuotaAlertThreshold}
                            isPreset={zedQuotaAlertThresholdIsPreset}
                            setValue={setZedQuotaAlertThreshold}
                            setCustomMode={setZedQuotaAlertThresholdCustomMode}
                          />
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </PlatformSettingsSection>

              <PlatformSettingsSection platformId={'cursor'} active={effectiveSelectedPlatformId === 'cursor'} keepMounted={isVisitedPlatform('cursor')} order={platformSettingsOrder.cursor}>
                <div className="settings-group">
                  <GeneralPlatformProxySettings platform="cursor" />
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.cursorRefreshInterval', '配额自动刷新')}</div>
                  <div className="row-desc">{t('settings.general.windsurfAutoRefreshDesc', '后台自动更新频率')}</div>
                </div>
                <div className="row-control">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                    {cursorAutoRefreshCustomMode ? (
                      <div className="settings-inline-input" style={{ minWidth: '120px', width: 'auto' }}>
                        <input
                          type="number"
                          min={1}
                          max={999}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={cursorAutoRefresh}
                          placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                          onChange={(e) => setCursorAutoRefresh(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(cursorAutoRefresh, 1, 999);
                            setCursorAutoRefresh(normalized);
                            setCursorAutoRefreshCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(cursorAutoRefresh, 1, 999);
                              setCursorAutoRefresh(normalized);
                              setCursorAutoRefreshCustomMode(false);
                            }
                          }}
                        />
                        <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                      </div>
                    ) : (
                      <SettingsRefreshPresetDropdown
                        value={cursorAutoRefresh}
                        isPreset={cursorAutoRefreshIsPreset}
                        setValue={setCursorAutoRefresh}
                        setCustomMode={setCursorAutoRefreshCustomMode}
                      />
                    )}
                  </div>
                </div>
              </div>

              {renderCurrentAccountRefreshRow('cursor')}
              {renderAccountLevelRefreshConfig('cursor')}

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.cursor.appPath', 'Grok Build 路径')}</div>
                  <div className="row-desc">{t('settings.general.codexAppPathDesc', '留空则使用默认路径')}</div>
                </div>
                <div className="row-control row-control--grow">
                  <div style={{ display: 'flex', gap: '8px', alignItems: 'center', flex: 1 }}>
                    <input
                      type="text"
                      className="settings-input settings-input--path"
                      value={cursorAppPath}
                      placeholder={t('settings.general.codexAppPathPlaceholder', '默认路径')}
                      onChange={(e) => setCursorAppPath(e.target.value)}
                    />
                    <button
                      className="btn btn-secondary"
                      onClick={() => handlePickAppPath('cursor')}
                      disabled={isAppPathResetDetecting('cursor')}
                    >
                      {t('settings.general.codexPathSelect', '选择')}
                    </button>
                    <button
                      className="btn btn-secondary"
                      onClick={() => handleResetAppPath('cursor')}
                      disabled={isAppPathResetDetecting('cursor')}
                    >
                      <RefreshCw size={16} className={isAppPathResetDetecting('cursor') ? 'spin' : undefined} />
                      {isAppPathResetDetecting('cursor')
                        ? t('common.loading', '加载中...')
                        : getResetLabelByTarget('cursor')}
                    </button>
                  </div>
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                  <div className="row-desc">{t('quickSettings.quotaAlert.hint', '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                </div>
                <div className="row-control">
                  <Switch
                    aria-label={t('quickSettings.quotaAlert.enable')}
                    checked={cursorQuotaAlertEnabled}
                    onChange={(e) => setCursorQuotaAlertEnabled(e.target.checked)}
                  />
                </div>
              </div>
              {cursorQuotaAlertEnabled && (
                <div className="settings-row anim-fade-up">
                  <div className="row-label">
                    <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                    <div className="row-desc">{t('quickSettings.quotaAlert.thresholdDesc', '任意模型配额低于此百分比时触发预警')}</div>
                  </div>
                  <div className="row-control">
                    {cursorQuotaAlertThresholdCustomMode ? (
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={0}
                          max={100}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={cursorQuotaAlertThreshold}
                          placeholder={t('quickSettings.inputPercent', '输入百分比')}
                          onChange={(e) => setCursorQuotaAlertThreshold(sanitizeNumberInput(e.target.value))}
                          onBlur={() => {
                            const normalized = normalizeNumberInput(cursorQuotaAlertThreshold, 0, 100);
                            setCursorQuotaAlertThreshold(normalized);
                            setCursorQuotaAlertThresholdCustomMode(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              const normalized = normalizeNumberInput(cursorQuotaAlertThreshold, 0, 100);
                              setCursorQuotaAlertThreshold(normalized);
                              setCursorQuotaAlertThresholdCustomMode(false);
                            }
                          }}
                        />
                        <span className="settings-input-unit">%</span>
                      </div>
                    ) : (
                      <SettingsThresholdPresetDropdown
                        value={cursorQuotaAlertThreshold}
                        isPreset={cursorQuotaAlertThresholdIsPreset}
                        setValue={setCursorQuotaAlertThreshold}
                        setCustomMode={setCursorQuotaAlertThresholdCustomMode}
                      />
                    )}
                  </div>
                </div>
              )}
            </div>
              </PlatformSettingsSection>
<PlatformSettingsSection platformId={'grok'} active={effectiveSelectedPlatformId === 'grok'} keepMounted={isVisitedPlatform('grok')} order={platformSettingsOrder.grok}>
                <div className="settings-group">
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.grok.cliPath', 'CLI 路径')}</div>
                      <div className="row-desc">
                        {grokCliStatus?.available
                          ? t('quickSettings.grok.cliDetected', '已检测 {{version}} · {{path}}', {
                              version: grokCliStatus.version || '--',
                              path: grokCliStatus.binaryPath || '--',
                            })
                          : t('quickSettings.grok.cliMissing', '未检测到 Grok CLI，可填写自定义路径')}
                      </div>
                    </div>
                    <div className="row-control settings-grok-cli-path">
                      <input
                        className="settings-input settings-input--path"
                        value={grokCliPath}
                        placeholder={grokCliStatus?.binaryPath || '~/.grok/bin/grok'}
                        onChange={(event) => {
                          setGrokCliPath(event.target.value);
                          setGrokCliStatusError(null);
                        }}
                      />
                      <button
                        type="button"
                        className="btn btn-secondary"
                        onClick={() => void saveGrokCliPath()}
                        disabled={grokCliSaving}
                      >
                        <Save size={14} />
                        {grokCliSaving ? t('common.loading', '加载中...') : t('common.save', '保存')}
                      </button>
                    </div>
                  </div>
                  {grokCliStatusError && <div className="form-error">{grokCliStatusError}</div>}

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">
                        {t('quickSettings.grok.syncOfficialAuthOnSwitch', '切号同步官方登录')}
                      </div>
                      <div className="row-desc">
                        {t(
                          'quickSettings.grok.syncOfficialAuthOnSwitchDesc',
                          '开启后，默认实例切换 OAuth 账号会写入官方 ~/.grok/auth.json；关闭时使用独立 GROK_HOME。API Key 和多开实例不改写官方登录。',
                        )}
                      </div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('quickSettings.grok.syncOfficialAuthOnSwitch')}
                        checked={grokSyncOfficialAuthOnSwitch}
                        onChange={(event) =>
                          setGrokSyncOfficialAuthOnSwitch(event.target.checked)
                        }
                      />
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">
                        {t(
                          'settings.general.grokOpencodeAuthOverwrite',
                          '切换 Grok 时覆盖 OpenCode 登录信息',
                        )}
                      </div>
                      <div className="row-desc">
                        {t(
                          'settings.general.grokOpencodeAuthOverwriteDesc',
                          '关闭后只切 Grok，不改 OpenCode 当前登录态',
                        )}
                      </div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('settings.general.grokOpencodeAuthOverwrite')}
                        checked={grokOpencodeAuthOverwriteOnSwitch}
                        onChange={(event) => {
                          const enabled = event.target.checked;
                          setGrokOpencodeAuthOverwriteOnSwitch(enabled);
                          if (!enabled) {
                            setGrokOpencodeSyncOnSwitch(false);
                          }
                        }}
                      />
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">
                        {t('settings.general.grokOpencodeRestart', '切换 Grok 时自动重启 OpenCode')}
                      </div>
                      <div className="row-desc">
                        {grokOpencodeAuthOverwriteOnSwitch
                          ? t(
                              'settings.general.grokOpencodeRestartDesc',
                              '覆盖 OpenCode 登录信息后重启，使授权立即生效',
                            )
                          : t(
                              'settings.general.grokOpencodeRestartRequiresOverwrite',
                              '请先开启“切换 Grok 时覆盖 OpenCode 登录信息”',
                            )}
                      </div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('settings.general.grokOpencodeRestart')}
                        checked={grokOpencodeSyncOnSwitch}
                        onChange={(event) => setGrokOpencodeSyncOnSwitch(event.target.checked)}
                        disabled={!grokOpencodeAuthOverwriteOnSwitch}
                      />
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.grokRefreshInterval', '配额自动刷新')}</div>
                      <div className="row-desc">{t('settings.general.windsurfAutoRefreshDesc', '后台自动更新频率')}</div>
                    </div>
                    <div className="row-control">
                      <div className="settings-inline-input">
                        <input
                          type="number"
                          min={-1}
                          max={999}
                          className="settings-select settings-select--input-mode settings-select--with-unit"
                          value={grokAutoRefresh}
                          onChange={(event) => {
                            if (/^-?\d*$/.test(event.target.value)) {
                              setGrokAutoRefresh(event.target.value);
                            }
                          }}
                          onBlur={() => setGrokAutoRefresh(normalizeNumberInput(grokAutoRefresh, -1, 999))}
                        />
                        <span className="settings-input-unit">{t('settings.general.minutes')}</span>
                      </div>
                    </div>
                  </div>

                  {renderCurrentAccountRefreshRow('grok')}
                  {renderAccountLevelRefreshConfig('grok')}

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">{t('quickSettings.quotaAlert.enable', '超额预警')}</div>
                      <div className="row-desc">{t('grok.quotaAlert.hint', '当当前账号任意配额项低于阈值时，发送原生通知并在页面提示快捷切号。')}</div>
                    </div>
                    <div className="row-control">
                      <Switch
                        aria-label={t('quickSettings.quotaAlert.enable')}
                        checked={grokQuotaAlertEnabled}
                        onChange={(event) => setGrokQuotaAlertEnabled(event.target.checked)}
                      />
                    </div>
                  </div>
                  {grokQuotaAlertEnabled && (
                    <div className="settings-row">
                      <div className="row-label">
                        <div className="row-title">{t('quickSettings.quotaAlert.threshold', '预警阈值')}</div>
                        <div className="row-desc">{t('grok.quotaAlert.thresholdDesc', '任意配额项低于此百分比时触发预警')}</div>
                      </div>
                      <div className="row-control">
                        <div className="settings-inline-input">
                          <input
                            type="number"
                            min={0}
                            max={100}
                            className="settings-select settings-select--input-mode settings-select--with-unit"
                            value={grokQuotaAlertThreshold}
                            onChange={(event) => setGrokQuotaAlertThreshold(sanitizeNumberInput(event.target.value))}
                            onBlur={() => setGrokQuotaAlertThreshold(normalizeNumberInput(grokQuotaAlertThreshold, 0, 100))}
                          />
                          <span className="settings-input-unit">%</span>
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              </PlatformSettingsSection>
            </div>
    </fieldset>
  );
}
