import { useInterfaceLayout } from '../layout/InterfaceLayout';
import './workspaceSettings.css';
import { useEffect, useRef, useState } from 'react';
import { Search } from 'lucide-react';
import { platformSettingTargets, settingsSections } from './features/settingsSections';
import { useTranslation } from 'react-i18next';
import { WorkspaceJump, type JumpTarget } from './WorkspaceJump';
import { focusWorkspaceTab, searchKeys, searchShortcut } from './workspaceShortcuts';
import { fieldDestinations, type FieldTab } from './features/settingsIndex';
import type { PlatformId } from '../../types/platform';
import { WorkspaceGuideSetting, useWorkspace, useWorkspacePageLinks } from './WorkspaceProvider';
import type { SettingsPageViewProps } from '../../pages/SettingsPageView';

type SettingsNavigation = Pick<SettingsPageViewProps, 'activeTab' | 'setActiveTab'> & {
  platforms: PlatformId[];
  selectedPlatform?: PlatformId | null;
  onPlatformChange: (platform: PlatformId) => void;
};
export function WorkspaceSettingsNavigation({ activeTab, setActiveTab, platforms, selectedPlatform, onPlatformChange }: SettingsNavigation) {
  const { t } = useTranslation();
  const { classic } = useInterfaceLayout();

  const { scope, visit } = useWorkspace();
  const [finding, setFinding] = useState(false);
  const [pending, setPending] = useState<{ tab: FieldTab; key: string } | null>(null);
  const nav = useRef<HTMLElement>(null);
  const pages = settingsSections.map(([id, Icon]) => ({
    key: id, icon: <Icon size={16} />, label: t(`settings.tabs.${id}`), active: activeTab === id,
    open: () => {
      setPending(null);
      setActiveTab(id);
      nav.current?.closest('.main-wrapper')?.scrollTo({ top: 0 });
    },
  }));
  const destinations: JumpTarget[] = [
    ...fieldDestinations(t, classic).map(({ key, label, tab, group, terms }) => ({
      id: key, group, label, terms,
      icon: pages.find(page => page.key === tab)?.icon,
      open: () => { setPending({ key, tab }); setActiveTab(tab); },
    })),
    ...platformSettingTargets(t, platforms, platform => {
      onPlatformChange(platform);
      setPending(null);
      setActiveTab('platforms');
      nav.current?.closest('.main-wrapper')?.scrollTo({ top: 0 });
    }).map(item => ({ ...item, active: activeTab === 'platforms' && item.id === 'platform.' + selectedPlatform })),
  ];
  useWorkspacePageLinks('settings', [...pages, ...destinations.map(({ id, label, icon, open, active }) =>
    ({ key: id, label, icon, active: !!active, open, searchOnly: true }))]);

  useEffect(() => {
    if (!pending || pending.tab !== activeTab) return;
    const panel = nav.current?.closest('.workspace-settings');
    if (!panel) return;
    let resetFocus: (() => void) | undefined;
    function locate() {
      const target = panel?.querySelector<HTMLElement>('[data-workspace-field="' + pending?.key + '"]');
      if (!target) return false;
      const row = target.closest<HTMLElement>('.settings-row') ?? target;
      const previousIndex = row.getAttribute('tabindex');
      if (!row.matches('button, input, a[href]')) row.tabIndex = -1;
      row.classList.add('workspace-found-setting');
      row.focus({ preventScroll: true });
      row.scrollIntoView({ block: 'center', inline: 'nearest' });
      resetFocus = () => {
        row.classList.remove('workspace-found-setting');
        if (previousIndex === null) row.removeAttribute('tabindex');
        else row.setAttribute('tabindex', previousIndex);
      };
      return true;
    }
    if (locate()) return resetFocus;
    // Network and CLI rows arrive after their asynchronous status reads.
    // A later click or keyboard action takes precedence over this search.
    const observer = new MutationObserver(() => {
      if (locate()) observer.disconnect();
    });
    const cancel = () => observer.disconnect();
    observer.observe(panel, { subtree: true, childList: true });
    panel.addEventListener('pointerdown', cancel, { once: true });
    panel.addEventListener('keydown', cancel, { once: true });
    return () => {
      cancel();
      panel.removeEventListener('pointerdown', cancel);
      panel.removeEventListener('keydown', cancel);
      resetFocus?.();
    };
  }, [pending, activeTab]);
  return (
    <nav className="workspace-settings-nav" aria-label={t('settings.title')} ref={nav}>
      <div className="workspace-settings-sections" onKeyDown={focusWorkspaceTab}>
        {pages.map(page => (
          <button type="button" key={page.key} className="workspace-nav-link" title={page.label} data-section={page.key}
            aria-current={page.active ? 'page' : undefined} onClick={() => { page.open(); if (!page.active) visit('settings:' + page.key); }}>
            {page.icon}<span>{page.label}</span>
          </button>
        ))}
      </div>
      <div className="workspace-settings-tools">
        {!classic && <WorkspaceGuideSetting />}
        <button className="workspace-plain-btn workspace-settings-find" type="button"
          aria-label={t('workspaceUi.searchSettings')}
          title={t('workspaceUi.searchSettings')} aria-keyshortcuts={searchKeys} onClick={() => setFinding(true)}>
          <Search size={15} /><span className="workspace-truncate">{t('workspaceUi.searchSettings')}</span><kbd dir="ltr">{searchShortcut}</kbd>
        </button>
      </div>
      {finding && <WorkspaceJump scope={scope} prefix="settings:" title={t('workspaceUi.searchSettings')} targets={destinations}
        onClose={() => setFinding(false)} />}
    </nav>
  );
}
