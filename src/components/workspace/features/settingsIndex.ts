import type { TFunction } from 'i18next';
import { isPlatformRuntimeSupported } from '../../../utils/platformRuntimeSupport';

// Only rows with a stable destination are registered. No settings values enter the search index.
export const settingsFields = {
  general: [
    'workspaceUi.replay',
    'settings.general.language',
    'settings.general.defaultTerminal',
    'settings.general.startupPage',
    'settings.general.appAutoLaunch',
    'settings.general.startupMinimized',
    'settings.general.rememberMainWindowState',
    'settings.general.closeBehavior',
    'settings.general.showTrayIcon',
    'settings.general.floatingCardStartup',
    'settings.general.floatingCardAlwaysOnTop',
    'settings.general.floatingCardStyle',
    'settings.general.floatingCardOpacity',
    'settings.general.floatingCardShowNow',
    'settings.general.autoUpdate',
    'settings.general.updateReminder',
    'settings.general.tokenKeeper',
    'settings.general.autoImportFromLocal',
    'settings.general.errorReporting',
  ],
  appearance: [
    'interfaceLayout.title',
    'settings.general.theme',
    'settings.general.themeColor',
    'settings.general.uiScale',
    'settings.general.reducedMotion',
    'settings.general.timeDisplayMode',
    'settings.general.topRightAdVisible',
    'settings.background.title',
  ],
  network: [
    'settings.network.wsService',
    'settings.network.reportService',
    'settings.network.externalTitle',
    'settings.general.externalNetwork',
    'settings.general.webdavAllowedDomains',
    'settings.network.proxyTitle',
  ],
  data: [
    'settings.general.dataDir',
    'settings.storageOverview.title',
    'settings.instanceCleanup.title',
    'settings.transfer.backup.directoryTitle',
    'settings.transfer.backup.title',
    'settings.transfer.exportTitle',
    'settings.transfer.importTitle',
    'settings.webdav.groupTitle',
    'settings.webdav.urlTitle',
    'settings.webdav.usernameTitle',
    'settings.webdav.remoteDirTitle',
    'settings.webdav.passwordTitle',
    'settings.webdav.retentionTitle',
  ],
  about: [
    'settings.about.checkUpdate',
    'settings.about.viewReleaseHistory',
    'settings.commandLine.title',
    'settings.commandLine.aiSetup',
    'settings.commandLine.mcpTitle',
    'settings.commandLine.skillTitle',
  ],
} as const;

export type FieldTab = keyof typeof settingsFields;

export function fieldDestinations(t: TFunction, classic = false) {
  const desktopCli = isPlatformRuntimeSupported('windows-or-macos');
  return (Object.keys(settingsFields) as FieldTab[]).flatMap(tab => settingsFields[tab]
    .filter(key => !classic || key !== 'workspaceUi.replay')
    .filter(key => desktopCli || !key.startsWith('settings.commandLine.'))
    .map(key => ({
      key, tab, label: t(key), group: t('settings.tabs.' + tab),
      terms: key === 'interfaceLayout.title'
        ? [t('interfaceLayout.classic'), t('interfaceLayout.modern')]
        : [key.slice(key.lastIndexOf('.') + 1)],
    })));
}
