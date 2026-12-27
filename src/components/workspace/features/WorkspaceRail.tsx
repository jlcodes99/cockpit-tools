import { useState, useEffect, lazy, Suspense, type ReactNode, type RefObject } from 'react';
import { useTranslation } from 'react-i18next';
import { Boxes, PanelLeftClose, PanelLeftOpen, Search, SlidersHorizontal } from 'lucide-react';
import type { WorkspaceNavProps } from '../WorkspaceNav';
import { RemoteEnvironmentSwitcher } from '../../remote-environment/RemoteEnvironmentSwitcher';
import { CodexServiceStat } from '../../codex/CodexServiceStat';
import { useDurableUiSetting } from '../../../hooks/useDurableUiSetting';
import { WORKSPACE_COLLAPSE_KEY } from '../../../utils/durableUiSettings';
import { WorkspaceIcon, type useWorkspaceCatalog } from '../useWorkspaceCatalog';
import { useWorkspace } from '../WorkspaceProvider';
import { WorkspaceMark } from '../WorkspaceMark';
import { jumpKeys, jumpShortcut } from '../workspaceShortcuts';
import { usePlatformsWithAccounts } from '../usePlatformsWithAccounts';
import { usePlatformLayoutStore } from '../../../stores/usePlatformLayoutStore';
import { railPlatforms, workspacePlatform } from '../workspaceNavigation';
import type { JumpTarget } from '../WorkspaceJump';
import './rail.css';

const RailQuota = lazy(() => import('./RailQuota'));
type RailProps = {
  shell: WorkspaceNavProps;
  nav: RefObject<HTMLElement | null>;
  brand: string;
  brandTitle: string;
  source: ReturnType<typeof useWorkspaceCatalog>;
  destinations: JumpTarget[];
  settings: JumpTarget;
  showJump: () => void;
  campaign: boolean;
  tools: JumpTarget[];
  update: ReactNode;
};

export function WorkspaceRail({ shell, nav, brand, brandTitle, source, destinations, settings, showJump,
  campaign, tools, update }: RailProps) {
  const { t } = useTranslation();
  const { view, save, visit } = useWorkspace();
  const { page, narrowWindow, setPage } = shell;
  const { pinned, remote, favorites } = source;
  const [expanded, setExpanded] = useState(false);
  useEffect(() => { setExpanded(false); }, [narrowWindow]);
  const folded = useDurableUiSetting(WORKSPACE_COLLAPSE_KEY) === '1';
  const compact = narrowWindow ? !expanded : folded;
  const collapse = t(compact ? 'nav.expandSidebar' : 'nav.collapseSidebar');
  const toggle = () => narrowWindow ? setExpanded(!expanded) : save(WORKSPACE_COLLAPSE_KEY, compact ? '0' : '1');
  const current = workspacePlatform(page);
  const here = page === 'dashboard' && !remote ? view : null;
  function entry(item: JumpTarget, active = item.active, suffix?: ReactNode, extra = '', text = item.label) {
    return (
      <button type="button" key={item.id} className={'workspace-nav-link workspace-rail-link ' + extra}
        onClick={() => { item.open(); if (!active) visit(item.id); }} title={item.label} aria-label={item.label} aria-current={active ? 'page' : undefined}>
        {item.icon}
        <span className="workspace-rail-caption">
          <span className="workspace-truncate">{text}</span>
          {suffix}
        </span>
      </button>
    );
  }
  const shortcut = (id: string) => {
    const item = tools.find(link => link.id === id);
    if (!item) return null;
    const keys: Record<string, string> = {
      'proxy-management': 'nav.toolLabels.proxy', 'mcp-manager': 'nav.toolLabels.mcp',
      'skills-manager': 'nav.toolLabels.skills', '2fa': 'nav.toolLabels.twoFactor',
      logs: 'nav.toolLabels.logs', manual: 'workspaceUi.manualShort',
    };
    return entry(item, page === id, null, '', keys[id] ? t(keys[id]) : item.label);
  };
  const catalog = destinations.find(item => item.id === 'platforms');
  const toolbox = destinations.find(item => item.id === 'tools');
  const populated = usePlatformsWithAccounts();
  const disabled = usePlatformLayoutStore(state => state.disabledPlatformIds);
  const platforms = remote ? pinned : [...favorites, ...railPlatforms(source, current, populated, disabled).slice(pinned.length)];
  const localApps = platforms.map(item => {
    if (item.id === 'api-relay') {
      return entry({ id: item.id, label: item.entry.label, group: '', icon: <WorkspaceIcon platform={item} />,
        open: () => setPage(item.page) }, page === item.page, campaign && <small>{t('apiKeyFun.campaign.badge')}</small>);
    }
    const service = item.id === 'codex_api_service';
    const icon = service && !item.entry.childIcon?.iconCustomDataUrl ? <Boxes size={18} /> : <WorkspaceIcon platform={item} />;
    const suffix = service ? <CodexServiceStat /> :
      !compact && !remote && ['codex', 'antigravity', 'claude_manager'].includes(item.id) ?
        <Suspense fallback={null}><RailQuota platform={item.id} /></Suspense> : null;
    const label = service && item.entry.label === t('codex.apiService.navTitle') ? t('codex.localAccess.title') : item.entry.label;
    return entry({ id: item.id, group: '', label, icon, open: () => setPage(item.page) },
      current === item.id || item.page === page, suffix);
  });
  return (
    <nav ref={nav} className={`workspace-rail${compact ? ' is-compact' : ''}`} aria-label={brand}>
      <div className="workspace-rail-header">
        <button type="button" className="workspace-brand-btn" onClick={shell.onEasterEggTriggerClick}
          title={brandTitle} aria-label={brandTitle}>
          <WorkspaceMark size={34} /><strong className="workspace-truncate">{brand}</strong>
          {shell.easterEggClickCount > 0 && <span>{shell.easterEggClickCount}</span>}
        </button>
        <button type="button" className="workspace-icon-btn workspace-rail-toggle" title={collapse}
          aria-label={collapse} aria-expanded={!compact} onClick={toggle}>
          {compact ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
        </button>
      </div>
      <div className="workspace-rail-start">
        <button type="button" className="workspace-nav-link workspace-rail-link workspace-jump-trigger"
          onClick={showJump} aria-keyshortcuts={jumpKeys} aria-label={t('workspaceUi.jump')}
          title={t('workspaceUi.jump') + ' · ' + jumpShortcut}>
          <Search size={17} /><span className="workspace-truncate">{t('workspaceUi.jump')}</span>
          <kbd dir="ltr">{jumpShortcut}</kbd>
        </button>
        {!remote && destinations.filter(item => item.id === 'home' || item.id === 'accounts')
          .map(item => entry(item, here === item.id))}
        <div className="workspace-rail-title">
          <span className="workspace-truncate">{t('workspaceUi.platforms')}</span>
          {!remote && <button type="button" className="workspace-icon-btn" title={t('platformLayout.title')}
            aria-label={t('platformLayout.title')} onClick={() => { visit('platform-layout'); shell.onOpenPlatformLayout(); }}><SlidersHorizontal size={14} /></button>}
        </div>
      </div>
      <div className="workspace-rail-scroll" data-workspace-target="navigation">
        {localApps}
      </div>
      <div className="workspace-rail-end">
        {catalog && entry({ ...catalog, label: t('nav.morePlatforms') },
          here === 'platforms', null, 'workspace-rail-more')}
      </div>
      <div className="workspace-rail-utilities">
        {toolbox && entry(toolbox, here === 'tools')}
        <div className={remote ? "workspace-rail-tools" : "workspace-rail-tools local-tools"}>
          {!remote && shortcut('proxy-management')}
          {!remote && shortcut('mcp-manager')}
          {!remote && shortcut('skills-manager')}
          {shortcut('2fa')}
          {shortcut('logs')}
          {!remote && shortcut('manual')}
        </div>
      </div>
      <div className="workspace-rail-footer">
        {update}
        <RemoteEnvironmentSwitcher showLabel={!compact} />
        {entry(settings, settings.active, null, 'workspace-settings-link')}
      </div>
    </nav>
  );
}
