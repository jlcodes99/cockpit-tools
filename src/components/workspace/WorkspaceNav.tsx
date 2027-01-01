import { useInterfaceLayout } from '../layout/InterfaceLayout';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ArrowDownToLine, Download, Gauge, LayoutGrid, RotateCw, Settings,
  ShieldCheck, UsersRound, Wrench,
} from 'lucide-react';
import type { Page } from '../../types/navigation';
import type { UpdateAction } from '../../types/updater';
import { useApiKeyFunCampaign } from '../../hooks/useApiKeyFunCampaign';
import { getPlatformLabel } from '../../utils/platformMeta';
import { handleWorkspaceShortcut } from './workspaceShortcuts';
import { useWorkspace } from './WorkspaceProvider';
import { workspacePageTargets, workspacePlatform } from './workspaceNavigation';
import { useWorkspaceCatalog, WorkspaceIcon, type WorkspaceDestination } from './useWorkspaceCatalog';
import { WorkspaceJump, type JumpTarget } from './WorkspaceJump';
import { useWorkspaceTools } from './WorkspaceTools';
import { serviceTabRegistry } from '../codex/serviceTabRegistry';
import { platformSettingTargets, settingsSections } from './features/settingsSections';
import { openCodexAccountProxies } from '../../utils/proxyManagementNavigation';
import { platformSettingSections } from '../../utils/platformSettingsOrder';
import { usePlatformLayoutStore } from '../../stores/usePlatformLayoutStore';
import { codexPageRegistry } from '../codex/codexPageRegistry';
import { fieldDestinations } from './features/settingsIndex';
import { WorkspaceRail } from './features/WorkspaceRail';
import { WorkspaceWelcome } from './WorkspaceWelcome';

export interface WorkspaceNavProps {
  classicNav?: React.ReactNode;
  pauseWelcome?: boolean;
  narrowWindow: boolean;
  page: Page;
  setPage: (page: Page) => void;
  onOpenPlatformLayout: () => void;
  easterEggClickCount: number;
  onEasterEggTriggerClick: () => void;
  hasBreakoutSession: boolean;
  updateAction: Pick<UpdateAction, 'state' | 'version' | 'progress'>;
  onUpdateActionClick: () => void;
  updateRemindersEnabled: boolean;
  onOpenLogViewer: () => void;
}

const appName = import.meta.env.VITE_COCKPIT_TOOLS_PROFILE === 'dev' ? 'Cockpit Tools Dev' : 'Cockpit Tools';

function WorkspaceUpdate({ updateAction, updateRemindersEnabled, onUpdateActionClick }: WorkspaceNavProps) {
  const { t } = useTranslation();
  const { state, version, progress } = updateAction;
  if (state === 'hidden' || (!updateRemindersEnabled && state === 'available')) return null;

  const versionNumber = version?.trim().replace(/^v/i, '');
  const target = versionNumber ? `v${versionNumber}` : '';
  const percent = state === 'downloading' ? `${Math.max(0, Math.min(100, Math.round(progress)))}%` : '';
  const label = t(`nav.quickUpdate.${state}`);
  const description = state === 'authorizing' ? t('update_notification.authorizing') : label;
  const title = [description, target, percent].filter(Boolean).join(' ');
  const Icon = state === 'ready' ? RotateCw : state === 'downloading' ? Download : ArrowDownToLine;
  return (
    <button type="button" className="workspace-icon-btn workspace-update" data-state={state} onClick={onUpdateActionClick}
      title={title} aria-label={title} disabled={state === 'installing'}>
      <span className="workspace-update-icon" aria-hidden="true"><Icon size={17} /></span>
      <span className="workspace-update-label workspace-truncate">{label}</span>
      {(percent || target) && (
        <span className="workspace-update-badge workspace-truncate"><bdi dir="ltr">{percent || target}</bdi></span>
      )}
      {percent && <span className="workspace-download" style={{ width: percent }} />}
    </button>
  );
}

export function WorkspaceNav(props: WorkspaceNavProps) {
  const { t } = useTranslation();
  const { page, setPage } = props;
  const { pageLinks, requestedLink, scope, view, setView, showAccounts } = useWorkspace();
  const source = useWorkspaceCatalog();
  const { catalog, favorites, remaining, remote } = source;
  const campaign = useApiKeyFunCampaign();
  const [jump, setJump] = useState<JumpTarget[] | null>(null);
  const nav = useRef<HTMLElement>(null);
  const currentPlatform = workspacePlatform(page);
  const group = currentPlatform ? getPlatformLabel(currentPlatform, t) : t('settings.title');
  const tools = useWorkspaceTools({
    onNavigate: setPage, onOpenLogViewer: props.onOpenLogViewer, onOpenPlatformLayout: props.onOpenPlatformLayout,
  }, source, true);
  const showJump = useCallback(() => {
    setJump(workspacePageTargets(page, group, pageLinks.current));
  }, [pageLinks, group, page]);
  useEffect(() => { setJump(null); }, [page, remote]);
  useLayoutEffect(() => {
    const root = nav.current;
    const wrapper = root?.closest('.workspace-shell')?.querySelector('.main-wrapper');
    wrapper?.scrollTo({ top: 0, left: 0 });
    const pending = requestedLink.current;
    if (pending && pending.owner !== currentPlatform && pending.owner !== page) requestedLink.current = null;
    const active = root?.querySelector<HTMLElement>('.workspace-rail-scroll [aria-current="page"]');
    active?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [currentPlatform, page, requestedLink, view]);
  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => handleWorkspaceShortcut(event, showJump);
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [showJump]);

  const directory = t('workspaceUi.platforms');
  const platformTarget = (item: WorkspaceDestination): JumpTarget => ({
    id: item.id, label: item.entry.label, icon: <WorkspaceIcon platform={item} />,
    active: page === item.page, group: item.group || directory,
    terms: [item.id, item.id === 'api-relay' ? 'APIKEY.FUN' : getPlatformLabel(item.id, t)],
    open: () => setPage(item.page),
  });
  const sections = [
    ['home', t('workspaceUi.home'), Gauge],
    ['accounts', t('workspaceUi.library'), UsersRound],
    ['platforms', directory, LayoutGrid],
    ['tools', t('workspaceUi.tools'), Wrench],
  ] as const;
  const destinations: JumpTarget[] = remote ? [
    ...catalog.map(platformTarget),
    { id: '2fa', label: t('nav.2faManager'), icon: <ShieldCheck size={17} />, group: t('workspaceUi.tools'),
      active: page === '2fa', open: () => setPage('2fa') },
  ] : sections.map(([id, label, Icon]) => ({
    id, label, icon: <Icon size={17} />, group: appName,
    active: page === 'dashboard' && view === id, terms: id === 'home' ? [t('nav.dashboard')] : undefined,
    open: () => { setView(id); setPage('dashboard'); },
  }));
  const settings: JumpTarget = { id: 'settings', label: t('nav.settings'), icon: <Settings size={18} />,
    group: appName, active: page === 'settings', open: () => setPage('settings') };
  const targets = useWorkspaceJumpTargets(source, props, jump && [
    ...jump.map(item => ({ ...item, currentPage: true })), ...destinations,
    ...(remote ? [] : [...favorites, ...remaining].map(platformTarget)),
    ...tools.flatMap(section => section.items.map(item => ({ ...item, active: item.id === page, group: item.group || section.label }))),
    settings,
  ]);
  const searchAccounts = (text: string) => {
    showAccounts('', text);
    setPage('dashboard');
  };
  const brandTitle = props.hasBreakoutSession ? t('breakout.resumeGameNav') : appName;
  return (
    <>
      {props.classicNav ?? <WorkspaceRail nav={nav} brand={appName} brandTitle={brandTitle} shell={props} source={source}
        destinations={destinations} settings={settings} showJump={showJump} campaign={!!campaign}
        tools={tools.flatMap(section => section.items)} update={<WorkspaceUpdate {...props} />} />}
      {jump && <WorkspaceJump scope={scope} targets={targets} onClose={() => setJump(null)}
        onSearch={remote ? undefined : searchAccounts} />}
      {!props.classicNav && !props.pauseWelcome && <WorkspaceWelcome remote={remote} onNavigate={setPage} />}
    </>
  );
}

// Resolve page-specific visits even when the owning page is not mounted.
// Mounted entries keep their actions, active state and the user's tab order.
export function useWorkspaceJumpTargets(
  { catalog, remote }: Pick<ReturnType<typeof useWorkspaceCatalog>, 'catalog' | 'remote'>,
  { page, setPage }: Pick<WorkspaceNavProps, 'page' | 'setPage'>,
  entries: JumpTarget[] | null,
) {
  const { t } = useTranslation();
  const { openPageLink } = useWorkspace();
  const { classic } = useInterfaceLayout();
  const disabledPlatforms = usePlatformLayoutStore(state => state.disabledPlatformIds);
  if (!entries) return [];
  const targets = new Map<string, JumpTarget>();
  for (const target of entries) {
    if (!targets.has(target.id)) targets.set(target.id, target);
  }
  if (remote) return [...targets.values()];

  const api = catalog.find(item => item.id === 'codex_api_service');
  if (api) {
    for (const tab of serviceTabRegistry(t)) {
      const id = api.id + ':' + tab.key;
      if (targets.get(id)?.currentPage) continue;
      targets.set(id, { id, label: tab.label, group: api.entry.label, icon: tab.icon,
        terms: [tab.key, 'Codex API'], searchOnly: true,
        open: () => { openPageLink(api.id, tab.key); setPage(api.page); } });
    }
  }
  for (const item of catalog) {
    if (item.id === 'codex_api_service') continue;
    if (item.id === 'codex' && !targets.has('codex:proxy')) {
      const proxy = codexPageRegistry(t).find(tab => tab.id === 'proxy');
      if (proxy) targets.set('codex:proxy', {
        id: 'codex:proxy', label: proxy.label, group: item.entry.label, icon: proxy.icon,
        terms: ['codex', 'proxy'], searchOnly: true, open: openCodexAccountProxies,
      });
    }
    const tab = item.id === 'claude_manager' ? 'desktop' : 'overview';
    const id = item.id + ':' + tab;
    if (targets.has(id)) continue;
    targets.set(id, {
      id, label: tab === 'desktop' ? t('claude.subPlatform.desktop') : t('overview.title'),
      group: item.entry.label, icon: <WorkspaceIcon platform={item} />,
      searchOnly: true, open: () => {
        if (item.id !== 'antigravity') openPageLink(item.id, tab);
        setPage(item.page);
      },
    });
  }
  const settingTargets = platformSettingTargets(t, platformSettingSections(disabledPlatforms), platform => {
    openPageLink('settings', 'platform.' + platform);
    if (page !== 'settings') setPage('settings');
  });
  for (const target of settingTargets) {
    const id = 'settings:' + target.id;
    const current = targets.get(id);
    targets.set(id, current ? { ...current, terms: target.terms } : { ...target, id, searchOnly: true });
  }
  for (const [key, Icon] of settingsSections) {
    const id = 'settings:' + key;
    if (!targets.has(id)) targets.set(id, {
      id, group: t('nav.settings'), icon: <Icon size={16} />, label: t('settings.tabs.' + key), searchOnly: true,
      open: () => { openPageLink('settings', key); setPage('settings'); },
    });
  }
  for (const { key, label, group, terms } of fieldDestinations(t, classic)) {
    const id = 'settings:' + key;
    targets.set(id, { id, label, group, terms, searchOnly: true, icon: <Settings size={16} />,
      open: () => {
        openPageLink('settings', key);
        if (page !== 'settings') setPage('settings');
      },
    });
  }
  return [...targets.values()];
}
