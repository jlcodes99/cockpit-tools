import type { ReactNode } from 'react';
import type { TFunction } from 'i18next';
import { ChartNoAxesCombined, Clock3, FolderOpen, Globe2, Layers, PanelTop, Server, Terminal } from 'lucide-react';
import type { CodexTab } from '../CodexOverviewTabsHeader';
import { CodexIcon } from '../icons/CodexIcon';

import { supportsPlatformCliTab } from '../../utils/platformCliSkill';

export interface CodexRegisteredPage { id: CodexTab; label: string; icon: ReactNode }
/** Header, More, layout and render guard consume this one live page registry. */
export function codexPageRegistry(t: TFunction): CodexRegisteredPage[] {
  const pages: CodexRegisteredPage[] = [
    { id: 'overview', label: t('overview.title'), icon: <CodexIcon className="tab-icon" /> },
    { id: 'providers', label: t('codex.modelProviders.tab'), icon: <Server className="tab-icon" /> },
    { id: 'wakeup', label: t('codex.wakeup.tab'), icon: <Clock3 className="tab-icon" /> },
    { id: 'instances', label: t('instances.title'), icon: <Layers className="tab-icon" /> },
    { id: 'commands', label: t('settings.desktopCli.entry'), icon: <Terminal className="tab-icon" /> },
    { id: 'sessions', label: t('codex.sessionManager.title'), icon: <FolderOpen className="tab-icon" /> },
    { id: 'proxy', label: t('codex.proxy.management'), icon: <Globe2 className="tab-icon" /> },
    { id: 'top-layout', label: t('codex.more.topLayoutTitle'), icon: <PanelTop className="tab-icon" /> },
    { id: 'quota-history', label: t('codex.quotaHistory.title'), icon: <ChartNoAxesCombined className="tab-icon" /> },
  ];
  return supportsPlatformCliTab() ? pages : pages.filter(page => page.id !== 'commands');
}
