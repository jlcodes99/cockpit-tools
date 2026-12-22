import { MenuBarLeftClickSetting } from '../components/MenuBarLeftClickSetting';
import { invoke } from '@tauri-apps/api/core';
import { normalizeLanguage } from '../i18n';
import { SettingsAccountTransferSection } from '../components/SettingsAccountTransferSection';
import './settings/Settings.css';
import { AlertCircle, RefreshCw } from 'lucide-react';
import { FloatingCardSettings, FloatingCardShowSetting } from './settings/FloatingCardSettings';
import { StartupPageSetting } from './settings/StartupPageSetting';
import { SettingsDropdown } from './settings/SettingsPresetDropdowns';
import type { SettingsPageViewProps } from './SettingsPageView';

export type SettingsGeneralPanelProps = SettingsPageViewProps;

/** 渲染设置页「通用」Tab（不含外观与平台设置）。 */
export function SettingsGeneralPanel(props: SettingsPageViewProps) {
  const {
    appAutoLaunchEnabled,
    autoImportFromLocalEnabled,
    autoImportScanBusy,
    autoImportScanSeqRef,
    autoImportScanStatus,
    autoInstall,
    autoInstallLoaded,
    autoInstallTouchedRef,
    closeBehavior,
    defaultTerminal,
    errorReportingEnabled,
    errorReportingSaving,
    floatingCardAlwaysOnTop,
    floatingCardShowOnStartup,
    generalLoaded,
    generalLoadFailed,
    handleErrorReportingEnabledChange,
    hideDockIcon,
    isMacOS,
    language,
    languageOptions,
    loadGeneralConfig,
    loadUpdateSettings,
    menuBarQuotaEnabled,
    menuBarLeftClickOpensMainWindow,
    setMenuBarLeftClickOpensMainWindow,
    menuBarQuotaPlatform,
    menuBarQuotaPlatformOptions,
    openMenuBarQuotaModal,
    rememberMainWindowState,
    setAppAutoLaunchEnabled,
    setAutoImportFromLocalEnabled,
    setAutoImportScanBusy,
    setAutoImportScanStatus,
    setAutoInstall,
    setCloseBehavior,
    setDefaultTerminal,
    setFloatingCardAlwaysOnTop,
    setFloatingCardShowOnStartup,
    setHideDockIcon,
    setShowTrayIcon,
    setLanguage,
    setMenuBarQuotaEnabled,
    setRememberMainWindowState,
    setStartupMinimized,
    setStartupPage,
    setTokenKeeperEnabled,
    setTrayIconStyle,
    setUpdateRemindersEnabled,
    startupMinimized,
    startupPage,
    t,
    terminalOptions,
    tokenKeeperEnabled,
    trayIconStyle,
    showTrayIcon,
    updateRemindersEnabled,
    updateRemindersLoaded,
    updateRemindersTouchedRef,
    updateSettingsLoadFailed,
  } = props;

  return (
          <>
          {(generalLoadFailed || updateSettingsLoadFailed) && (
            <div className="settings-load-error" role="alert">
              <AlertCircle size={16} />
              <span>{t('common.failed')}</span>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => {
                  if (generalLoadFailed) void loadGeneralConfig();
                  if (updateSettingsLoadFailed) void loadUpdateSettings();
                }}
              >
                <RefreshCw size={14} />
                {t('common.refresh')}
              </button>
            </div>
          )}
          <SettingsAccountTransferSection directoryEntryOnly />
          <fieldset
            className="settings-general-fieldset anim-tab-enter"
            disabled={!generalLoaded}
            aria-busy={!generalLoaded}
          >
            <div className="group-title">{t('settings.general.commonTitle', '通用')}</div>
            <div className="settings-group">
              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.language')}</div>
                  <div className="row-desc">{t('settings.general.languageDesc')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={language}
                    options={languageOptions.map((option) => ({
                      value: option.value,
                      label: option.label,
                    }))}
                    onChange={(nextValue) => setLanguage(normalizeLanguage(nextValue))}
                    ariaLabel={t('settings.general.language')}
                  />
                </div>
              </div>




              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.defaultTerminal', '默认终端')}</div>
                  <div className="row-desc">{t('settings.general.defaultTerminalDesc', 'CLI 打开时使用的终端')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={defaultTerminal}
                    options={terminalOptions.map((option) => ({
                      value: option.value,
                      label: option.label,
                    }))}
                    onChange={setDefaultTerminal}
                    ariaLabel={t('settings.general.defaultTerminal', '默认终端')}
                  />
                </div>
              </div>



              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.closeBehavior')}</div>
                  <div className="row-desc">{t('settings.general.closeBehaviorDesc')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={closeBehavior}
                    options={[
                      { value: 'ask', label: t('settings.general.closeBehaviorAsk') },
                      {
                        value: 'minimize',
                        label: t(showTrayIcon ? 'settings.general.closeBehaviorMinimize' : 'closeDialog.minimizeWindow'),
                      },
                      { value: 'quit', label: t('settings.general.closeBehaviorQuit') },
                    ]}
                    onChange={(nextValue) => setCloseBehavior(nextValue as 'ask' | 'minimize' | 'quit')}
                    ariaLabel={t('settings.general.closeBehavior')}
                  />
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t('settings.general.startupMinimized', '启动后自动最小化')}
                  </div>
                  <div className="row-desc">
                    {t(
                      'settings.general.startupMinimizedDesc',
                      '应用启动完成后自动最小化主窗口，可从 Dock、任务栏或托盘恢复'
                    )}
                  </div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={startupMinimized ? 'true' : 'false'}
                    options={[
                      { value: 'false', label: t('common.disable', '停用') },
                      { value: 'true', label: t('common.enable', '启用') },
                    ]}
                    onChange={(nextValue) => setStartupMinimized(nextValue === 'true')}
                    ariaLabel={t('settings.general.startupMinimized', '启动后自动最小化')}
                  />
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t('settings.general.rememberMainWindowState', '记住主窗口位置和大小')}
                  </div>
                  <div className="row-desc">
                    {t(
                      'settings.general.rememberMainWindowStateDesc',
                      '重启或从托盘重新打开时恢复主窗口位置和大小；默认关闭'
                    )}
                  </div>
                </div>
                <div className="row-control">
                  <label className="switch">
                    <input
                      type="checkbox"
                      checked={rememberMainWindowState}
                      onChange={(event) => setRememberMainWindowState(event.target.checked)}
                    />
                    <span className="slider"></span>
                  </label>
                </div>
              </div>


              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.autoUpdate')}</div>
                  <div className="row-desc">{t('settings.general.autoUpdateDesc')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={autoInstall ? 'true' : 'false'}
                    disabled={!autoInstallLoaded}
                    options={[
                      { value: 'false', label: t('settings.general.autoUpdateOff') },
                      { value: 'true', label: t('settings.general.autoUpdateOn') },
                    ]}
                    onChange={(nextValue) => {
                      autoInstallTouchedRef.current = true;
                      setAutoInstall(nextValue === 'true');
                    }}
                    ariaLabel={t('settings.general.autoUpdate')}
                  />
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.updateReminder')}</div>
                  <div className="row-desc">{t('settings.general.updateReminderDesc')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={updateRemindersEnabled ? 'true' : 'false'}
                    disabled={!updateRemindersLoaded}
                    options={[
                      { value: 'true', label: t('settings.general.updateReminderOn') },
                      { value: 'false', label: t('settings.general.updateReminderOff') },
                    ]}
                    onChange={(nextValue) => {
                      updateRemindersTouchedRef.current = true;
                      setUpdateRemindersEnabled(nextValue === 'true');
                    }}
                    ariaLabel={t('settings.general.updateReminder')}
                  />
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.showTrayIcon')}</div>
                  <div className="row-desc">{t('settings.general.showTrayIconDesc')}</div>
                </div>
                <div className="row-control">
                  <label className="switch">
                    <input
                      type="checkbox"
                      aria-label={t('settings.general.showTrayIcon')}
                      checked={showTrayIcon}
                      onChange={(event) => setShowTrayIcon(event.target.checked)}
                    />
                    <span className="slider"></span>
                  </label>
                </div>
              </div>

              {isMacOS && (
                <>
                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">
                        {t('settings.general.hideDockIcon', '是否隐藏Dock图标（仅 macOS）')}
                      </div>
                      <div className="row-desc">
                        {t(
                          'settings.general.hideDockIconDesc',
                          '独立控制程序坞图标显示状态，不受窗口最小化行为影响'
                        )}
                      </div>
                    </div>
                    <div className="row-control">
                      <SettingsDropdown
                        value={hideDockIcon ? 'true' : 'false'}
                        options={[
                          { value: 'false', label: t('settings.general.hideDockIconOff', '否（显示Dock图标）') },
                          { value: 'true', label: t('settings.general.hideDockIconOn', '是（隐藏Dock图标）') },
                        ]}
                        onChange={(nextValue) => setHideDockIcon(nextValue === 'true')}
                        ariaLabel={t('settings.general.hideDockIcon', '是否隐藏Dock图标（仅 macOS）')}
                      />
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">
                        {t('settings.general.trayIconStyle', '菜单栏图标样式（仅 macOS）')}
                      </div>
                      <div className="row-desc">
                        {t(
                          'settings.general.trayIconStyleDesc',
                          '选择系统单色图标或原彩色 App 图标'
                        )}
                      </div>
                    </div>
                    <div className="row-control">
                      <SettingsDropdown
                        value={trayIconStyle}
                        disabled={!showTrayIcon}
                        options={[
                          { value: 'template', label: t('settings.general.trayIconStyleTemplate', '单色图标') },
                          { value: 'color', label: t('settings.general.trayIconStyleColor', '彩色图标') },
                        ]}
                        onChange={(nextValue) =>
                          setTrayIconStyle(nextValue === 'color' ? 'color' : 'template')
                        }
                        ariaLabel={t('settings.general.trayIconStyle', '菜单栏图标样式（仅 macOS）')}
                      />
                    </div>
                  </div>

                  <MenuBarLeftClickSetting
                    opensMainWindow={menuBarLeftClickOpensMainWindow}
                    disabled={!showTrayIcon}
                    onChange={setMenuBarLeftClickOpensMainWindow}
                  />

                  <div className="settings-row">
                    <div className="row-label">
                      <div className="row-title">
                        {t('settings.general.menuBarQuota', '菜单栏显示实时额度')}
                      </div>
                      <div className="row-desc">
                        {showTrayIcon && menuBarQuotaEnabled
                          ? t(
                              'settings.general.menuBarQuotaEnabledDesc',
                              '已启用 · {{platform}} · 显示该平台当前账号的可用额度',
                              {
                                platform:
                                  menuBarQuotaPlatformOptions.find(
                                    (option) => option.value === menuBarQuotaPlatform
                                  )?.label ?? menuBarQuotaPlatform,
                              }
                            )
                          : t(
                              'settings.general.menuBarQuotaDesc',
                              '启用后在菜单栏图标旁显示所选平台当前账号的剩余额度；平台等专属选项在弹框中配置'
                            )}
                      </div>
                    </div>
                    <div className="row-control">
                      <SettingsDropdown
                        value={showTrayIcon && menuBarQuotaEnabled ? 'true' : 'false'}
                        disabled={!showTrayIcon}
                        options={[
                          { value: 'false', label: t('common.disable', '停用') },
                          { value: 'true', label: t('common.enable', '启用') },
                        ]}
                        onChange={(nextValue) => {
                          if (nextValue === 'true') {
                            openMenuBarQuotaModal(menuBarQuotaEnabled ? 'edit' : 'enable');
                            return;
                          }
                          setMenuBarQuotaEnabled(false);
                        }}
                        ariaLabel={t('settings.general.menuBarQuota', '菜单栏显示实时额度')}
                      />
                      {showTrayIcon && menuBarQuotaEnabled ? (
                        <button
                          type="button"
                          className="btn btn-secondary"
                          onClick={() => openMenuBarQuotaModal('edit')}
                        >
                          {t('settings.general.menuBarQuotaConfigure', '配置')}
                        </button>
                      ) : null}
                    </div>
                  </div>
                </>
              )}

              <FloatingCardSettings
                startup={floatingCardShowOnStartup} onTop={floatingCardAlwaysOnTop}
                onStartupChange={setFloatingCardShowOnStartup} onTopChange={setFloatingCardAlwaysOnTop}
              />

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">{t('settings.general.appAutoLaunch')}</div>
                  <div className="row-desc">{t('settings.general.appAutoLaunchDesc')}</div>
                </div>
                <div className="row-control">
                  <SettingsDropdown
                    value={appAutoLaunchEnabled ? 'true' : 'false'}
                    options={[
                      { value: 'false', label: t('common.disable', '停用') },
                      { value: 'true', label: t('common.enable', '启用') },
                    ]}
                    onChange={(nextValue) => setAppAutoLaunchEnabled(nextValue === 'true')}
                    ariaLabel={t('settings.general.appAutoLaunch')}
                  />
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t('settings.general.tokenKeeper', '后台授权保活')}
                  </div>
                  <div className="row-desc">
                    {t(
                      'settings.general.tokenKeeperDesc',
                      '仅在授权快过期时分批刷新账号 Token，降低大量账号场景下的后台请求压力。',
                    )}
                  </div>
                </div>
                <div className="row-control">
                  <label className="switch">
                    <input
                      type="checkbox"
                      checked={tokenKeeperEnabled}
                      onChange={(e) => setTokenKeeperEnabled(e.target.checked)}
                    />
                    <span className="slider"></span>
                  </label>
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t('settings.general.autoImportFromLocal', '本机账号自动导入')}
                  </div>
                  <div className="row-desc">
                    {t(
                      'settings.general.autoImportFromLocalDesc',
                      '开启后会立即扫描本机客户端登录状态并导入当前账号；之后当官方客户端更换登录时自动导入。首次可能弹出系统钥匙串授权，请选择「始终允许」。',
                    )}
                    {autoImportScanStatus ? (
                      <div
                        className="row-desc-extra"
                        style={{
                          marginTop: 6,
                          opacity: autoImportScanBusy ? 0.9 : 1,
                        }}
                      >
                        {autoImportScanStatus}
                      </div>
                    ) : null}
                  </div>
                </div>
                <div className="row-control">
                  <label className="switch">
                    <input
                      type="checkbox"
                      checked={autoImportFromLocalEnabled}
                      onChange={(e) => {
                        const enabled = e.target.checked;
                        setAutoImportFromLocalEnabled(enabled);
                        if (!enabled) {
                          // 作废进行中的扫描结果，避免关了之后又刷回完成文案
                          autoImportScanSeqRef.current += 1;
                          setAutoImportScanBusy(false);
                          setAutoImportScanStatus(
                            autoImportScanBusy
                              ? t(
                                  'settings.general.autoImportFromLocalScanCancelled',
                                  '已关闭，后台扫描将忽略结果',
                                )
                              : '',
                          );
                          return;
                        }
                        const scanSeq = ++autoImportScanSeqRef.current;
                        setAutoImportScanBusy(true);
                        setAutoImportScanStatus(
                          t(
                            'settings.general.autoImportFromLocalScanning',
                            '正在扫描本机账号，可随时关闭…',
                          ),
                        );
                        void (async () => {
                          try {
                            // 等 patch 自动保存生效后再扫（debounce 300ms）
                            await new Promise((resolve) => window.setTimeout(resolve, 450));
                            if (autoImportScanSeqRef.current !== scanSeq) {
                              return;
                            }
                            const result = await invoke<{
                              scanned: number;
                              imported: number;
                              failed: number;
                              platforms: string[];
                            }>('scan_auto_local_import');
                            if (autoImportScanSeqRef.current !== scanSeq) {
                              return;
                            }
                            if (result.imported > 0) {
                              setAutoImportScanStatus(
                                t('settings.general.autoImportFromLocalScanDone', {
                                  imported: result.imported,
                                  scanned: result.scanned,
                                  defaultValue:
                                    '扫描完成：发现 {{scanned}} 个本机登录，已导入 {{imported}} 个',
                                }),
                              );
                            } else if (result.failed > 0) {
                              setAutoImportScanStatus(
                                t(
                                  'settings.general.autoImportFromLocalScanPartial',
                                  '扫描完成：未成功导入，部分平台失败，可到账号页手动导入',
                                ),
                              );
                            } else {
                              setAutoImportScanStatus(
                                t(
                                  'settings.general.autoImportFromLocalScanEmpty',
                                  '扫描完成：未发现可导入的本机登录',
                                ),
                              );
                            }
                          } catch (err) {
                            if (autoImportScanSeqRef.current !== scanSeq) {
                              return;
                            }
                            console.error('本机账号自动导入扫描失败:', err);
                            setAutoImportScanStatus(
                              t('settings.general.autoImportFromLocalScanFailed', {
                                error: String(err),
                                defaultValue: '扫描失败：{{error}}',
                              }),
                            );
                          } finally {
                            if (autoImportScanSeqRef.current === scanSeq) {
                              setAutoImportScanBusy(false);
                            }
                          }
                        })();
                      }}
                    />
                    <span className="slider"></span>
                  </label>
                </div>
              </div>

              <div className="settings-row">
                <div className="row-label">
                  <div className="row-title">
                    {t('settings.general.errorReporting')}
                  </div>
                  <div className="row-desc">
                    {t('settings.general.errorReportingDesc')}
                  </div>
                </div>
                <div className="row-control">
                  <label className="switch">
                    <input
                      type="checkbox"
                      checked={errorReportingEnabled}
                      disabled={errorReportingSaving}
                      onChange={(e) => void handleErrorReportingEnabledChange(e.target.checked)}
                    />
                    <span className="slider"></span>
                  </label>
                </div>
              </div>

              <FloatingCardShowSetting />



              <StartupPageSetting value={startupPage} onChange={setStartupPage} />
            </div>


          </fieldset>
          </>
        );
}
