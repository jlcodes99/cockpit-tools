import { MenuBarLeftClickSetting } from '../components/MenuBarLeftClickSetting';
import { invoke } from '@tauri-apps/api/core';
import { normalizeLanguage } from '../i18n';
import './settings/Settings.css';
import { Languages, Terminal, Monitor, PanelsTopLeft, Clock3 } from 'lucide-react';
import { FloatingCardSettings, FloatingCardShowSetting } from './settings/FloatingCardSettings';
import { StartupPageSetting } from './settings/StartupPageSetting';
import { SettingsDropdown } from './settings/SettingsPresetDropdowns';
import type { SettingsPageViewProps } from './SettingsPageView';
import { Switch } from '../components/ui/Switch';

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
    handleErrorReportingEnabledChange,
    hideDockIcon,
    isMacOS,
    language,
    languageOptions,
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
  } = props;

  return (
    <fieldset
      className="settings-general-fieldset anim-tab-enter"
      disabled={!generalLoaded}
      aria-busy={!generalLoaded}
    >
      <div className="settings-essentials">
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.language"><Languages size={16} aria-hidden />{t('settings.general.language')}</div>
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
            <div className="row-title" data-workspace-field="settings.general.defaultTerminal"><Terminal size={16} aria-hidden />{t('settings.general.defaultTerminal', '默认终端')}</div>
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
      </div>

      <h3 className="group-title"><Monitor size={17} aria-hidden />{t('settings.general.startupAndWindow')}</h3>
      <div className="settings-group">
        <StartupPageSetting value={startupPage} onChange={setStartupPage} />
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.appAutoLaunch">{t('settings.general.appAutoLaunch')}</div>
            <div className="row-desc">{t('settings.general.appAutoLaunchDesc')}</div>
          </div>
          <div className="row-control">
            <Switch
              aria-label={t('settings.general.appAutoLaunch')}
              checked={appAutoLaunchEnabled}
              onChange={(event) => setAppAutoLaunchEnabled(event.target.checked)}
            />
          </div>
        </div>
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.startupMinimized">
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
            <Switch
              aria-label={t('settings.general.startupMinimized')}
              checked={startupMinimized}
              onChange={(event) => setStartupMinimized(event.target.checked)}
            />
          </div>
        </div>

        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.rememberMainWindowState">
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
            <Switch
              aria-label={t('settings.general.rememberMainWindowState')}
              checked={rememberMainWindowState}
              onChange={(event) => setRememberMainWindowState(event.target.checked)}
            />
          </div>
        </div>
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.closeBehavior">{t('settings.general.closeBehavior')}</div>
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
      </div>

      <h3 className="group-title"><PanelsTopLeft size={17} aria-hidden />{t('settings.general.trayAndFloating')}</h3>
      <div className="settings-group">
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.showTrayIcon">{t('settings.general.showTrayIcon')}</div>
            <div className="row-desc">{t('settings.general.showTrayIconDesc')}</div>
          </div>
          <div className="row-control">
            <Switch
              aria-label={t('settings.general.showTrayIcon')}
              checked={showTrayIcon}
              onChange={(event) => setShowTrayIcon(event.target.checked)}
            />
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
                <Switch
                  aria-label={t('settings.general.hideDockIcon')}
                  checked={hideDockIcon}
                  onChange={(event) => setHideDockIcon(event.target.checked)}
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
                {showTrayIcon && menuBarQuotaEnabled ? (
                  <button
                    type="button"
                    className="btn btn-secondary"
                    onClick={() => openMenuBarQuotaModal('edit')}
                  >
                    {t('settings.general.menuBarQuotaConfigure', '配置')}
                  </button>
                ) : null}
                <Switch
                  aria-label={t('settings.general.menuBarQuota')}
                  checked={showTrayIcon && menuBarQuotaEnabled}
                  disabled={!showTrayIcon}
                  onChange={(event) => {
                    if (event.target.checked) {
                      openMenuBarQuotaModal(menuBarQuotaEnabled ? 'edit' : 'enable');
                      return;
                    }
                    setMenuBarQuotaEnabled(false);
                  }}
                />
              </div>
            </div>
          </>
        )}

        <FloatingCardSettings
          startup={floatingCardShowOnStartup} onTop={floatingCardAlwaysOnTop}
          onStartupChange={setFloatingCardShowOnStartup} onTopChange={setFloatingCardAlwaysOnTop}
        />
        <FloatingCardShowSetting />
      </div>

      <h3 className="group-title"><Clock3 size={17} aria-hidden />{t('settings.general.backgroundTasks')}</h3>
      <div className="settings-group">
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.autoUpdate">{t('settings.general.autoUpdate')}</div>
            <div className="row-desc">{t('settings.general.autoUpdateDesc')}</div>
          </div>
          <div className="row-control">
            <Switch
              aria-label={t('settings.general.autoUpdate')}
              checked={autoInstall}
              disabled={!autoInstallLoaded}
              onChange={(event) => {
                autoInstallTouchedRef.current = true;
                setAutoInstall(event.target.checked);
              }}
            />
          </div>
        </div>

        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.updateReminder">{t('settings.general.updateReminder')}</div>
            <div className="row-desc">{t('settings.general.updateReminderDesc')}</div>
          </div>
          <div className="row-control">
            <Switch
              aria-label={t('settings.general.updateReminder')}
              checked={updateRemindersEnabled}
              disabled={!updateRemindersLoaded}
              onChange={(event) => {
                updateRemindersTouchedRef.current = true;
                setUpdateRemindersEnabled(event.target.checked);
              }}
            />
          </div>
        </div>
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.tokenKeeper">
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
            <Switch
              aria-label={t('settings.general.tokenKeeper')}
              checked={tokenKeeperEnabled}
              onChange={(e) => setTokenKeeperEnabled(e.target.checked)}
            />
          </div>
        </div>

        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.autoImportFromLocal">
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
            <Switch
              aria-label={t('settings.general.autoImportFromLocal')}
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
          </div>
        </div>

        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.errorReporting">
              {t('settings.general.errorReporting')}
            </div>
            <div className="row-desc">
              {t('settings.general.errorReportingDesc')}
            </div>
          </div>
          <div className="row-control">
            <Switch
              aria-label={t('settings.general.errorReporting')}
              checked={errorReportingEnabled}
              disabled={errorReportingSaving}
              onChange={(e) => void handleErrorReportingEnabledChange(e.target.checked)}
            />
          </div>
        </div>
      </div>
    </fieldset>
  );
}
