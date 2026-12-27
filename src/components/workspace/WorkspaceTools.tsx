import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import {
  AlarmClock, ArrowUpRight, BarChart3, Blocks, BookOpen, CalendarRange, ChevronDown, FileText, FolderOpen,
  Globe2, Layers, PlugZap, ShieldCheck, SlidersHorizontal, Terminal, X, type LucideIcon,
} from 'lucide-react';
import type { Page } from '../../types/navigation';
import { codexPageRegistry } from '../codex/codexPageRegistry';
import { providerOverviewTabs } from '../platform/providerOverviewTabs';
import { getPlatformLabel } from '../../utils/platformMeta';
import { openProxyManagement } from '../../utils/proxyManagementNavigation';
import { useWorkspace } from './WorkspaceProvider';
import { workspaceQuery } from './workspaceNavigation';
import { useWorkspaceCatalog, WorkspaceIcon, type WorkspacePlatform } from './useWorkspaceCatalog';
import type { JumpTarget } from './WorkspaceJump';
import { WorkspaceSearch } from './WorkspaceSearch';
import './workspaceHome.css';

type ToolProps = {
  onNavigate: (page: Page) => void;
  onOpenLogViewer: () => void;
  onOpenPlatformLayout: () => void;
};

type Tools = ReturnType<typeof useWorkspaceCatalog>;
type Tool = JumpTarget & { platform?: WorkspacePlatform; task?: string };
type ToolSection = { label: string; items: Tool[] };

export function useWorkspaceTools({ onNavigate, onOpenLogViewer, onOpenPlatformLayout }: ToolProps,
  { pinned, others, remote, relay }: Tools, visible = true) {
  const { t } = useTranslation();
  const { openPageLink } = useWorkspace();
  const groups: ToolSection[] = [];
  if (!visible) return groups;
  function group(label: string) {
    const items: Tool[] = [];
    groups.push({ label, items });
    return items;
  }
  const active = group(t('workspaceUi.operations'));
  const access = group(t('workspaceUi.connections'));
  const extensions = group(t('workspaceUi.developerTools'));
  const support = group(t('workspaceUi.support'));
  const add = (list: Tool[], id: string, label: string, Icon: LucideIcon, action: () => void) =>
    list.push({ id, label, group: '', icon: <Icon size={18} />, open: action });
  if (!remote) {
    for (const platform of [...pinned, ...others]) {
      const { id, entry, page } = platform;
      function destination(section: Tool[], task: string, label: string, icon: ReactNode, direct?: Page) {
        section.push({
          id: id + ':' + task, label, task, platform, icon, group: entry.label,
          terms: [id, task, getPlatformLabel(id, t), platform.group ?? ''],
          open: () => {
            if (!direct) openPageLink(id, task);
            onNavigate(direct ?? page);
          },
        });
      }
      if (id === 'codex') {
        for (const tab of codexPageRegistry(t)) {
          if (tab.id === 'overview' || tab.id === 'proxy') continue;
          const section = tab.id === 'providers' ? access : tab.id === 'top-layout' ? support : active;
          destination(section, tab.id, tab.label, tab.icon);
        }
      } else if (id === 'antigravity') {
        destination(active, 'instances', t('instances.title'), <Layers size={18} />, 'instances');
        destination(active, 'wakeup', t('wakeup.title'), <AlarmClock size={18} />, 'wakeup');
        destination(active, 'antigravity-usage', t('antigravityTokenUsage.tab'), <BarChart3 size={18} />, 'antigravity-usage');
        destination(active, 'verification', t('wakeup.verification.title'), <ShieldCheck size={18} />, 'verification');
        destination(active, 'antigravity-forecast', t('antigravityTokenUsage.forecast.tab'), <CalendarRange size={18} />, 'antigravity-forecast');
      } else if (id === 'claude_manager') {
        destination(active, 'instances', t('instances.title'), <Layers size={18} />);
        destination(extensions, 'cli', t('claude.subPlatform.cli'), <Terminal size={18} />, 'claude-cli');
      } else if (id === 'codex_api_service') {
        destination(access, 'overview', entry.label, <PlugZap size={18} />);
      } else {
        for (const tab of providerOverviewTabs(id)) {
          if (tab === 'instances') destination(active, tab, t('instances.title'), <Layers size={18} />);
          if (tab === 'sessions') destination(active, tab, t('codex.sessionManager.title'), <FolderOpen size={18} />);
          if (tab === 'usage') destination(active, tab, t('t3code.usageStats.tab'), <BarChart3 size={18} />);
        }
      }
    }
    add(access, 'proxy-management', t('codex.proxy.management'), Globe2, () => openProxyManagement());
    if (relay) add(access, 'api-relay', relay.label, PlugZap, () => onNavigate('api-relay'));
    add(extensions, 'mcp-manager', t('nav.mcpManager'), PlugZap, () => onNavigate('mcp-manager'));
    add(extensions, 'skills-manager', t('nav.skillsManager'), Blocks, () => onNavigate('skills-manager'));
    add(support, 'platform-layout', t('platformLayout.title'), SlidersHorizontal, onOpenPlatformLayout);
    add(support, 'manual', t('nav.manual'), BookOpen, () => onNavigate('manual'));
  }
  add(access, '2fa', t('nav.2faManager'), ShieldCheck, () => onNavigate('2fa'));
  add(support, 'logs', t('nav.logs'), FileText, onOpenLogViewer);
  return groups.filter(section => section.items.length);
}

function PlatformChoices({ sections }: { sections: ToolSection[] }) {
  const { t } = useTranslation();
  const grouped = new Map<string, { label: string; platform?: WorkspacePlatform; items: Tool[] }>();
  for (const section of sections) {
    for (const item of section.items) {
      const platform = item.platform;
      const key = platform?.id ?? 'shared';
      let group = grouped.get(key);
      if (!group) {
        group = { label: platform?.entry.label ?? t('settings.tabs.general'), platform, items: [] };
        grouped.set(key, group);
      }
      group.items.push(item);
    }
  }
  return <div className="workspace-tools-platforms">
    {[...grouped].map(([id, group]) => (
      <section key={id} className="workspace-tools-platform">
        <h2>{group.platform ? <WorkspaceIcon platform={group.platform} /> : <Blocks size={18} />}
          <span className="workspace-truncate" title={group.label}>{group.label}</span>
        </h2>
        <div>{group.items.map(item => (
          <button key={item.id} type="button" className="workspace-plain-btn" onClick={item.open} title={item.label}>
            {item.icon}<span className="workspace-truncate">{item.label}</span>
          </button>
        ))}</div>
      </section>
    ))}
  </div>;
}

function TaskChoices({ items }: { items: Tool[] }) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(false);
  const first = items[0];
  const label = t(expanded ? 'common.collapse' : 'common.expand');
  return (
    <div className="workspace-task">
      <div className="workspace-task-heading">
        {first.icon}<strong className="workspace-truncate" title={first.label}>{first.label}</strong>
        {items.length > 3 && (
          <button type="button" className="workspace-plain-btn workspace-task-more" title={label}
            aria-expanded={expanded} aria-label={label + ' · ' + first.label} onClick={() => setExpanded(!expanded)}>
            {expanded ? label : '+' + (items.length - 3)}<ChevronDown size={14} />
          </button>
        )}
      </div>
      <div className="workspace-task-choices">
        {(expanded ? items : items.slice(0, 3)).map(item => (
          <button type="button" className="workspace-plain-btn workspace-task-link" key={item.id}
            title={item.group + ' · ' + item.label} aria-label={item.group + ' · ' + item.label} onClick={item.open}>
            {item.platform && <WorkspaceIcon platform={item.platform} size={16} />}
            <span className="workspace-truncate">{item.group}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

function ToolGroup({ group }: { group: ToolSection }) {
  const buckets = new Map<string, Tool[]>();
  for (const item of group.items) {
    const key = item.task ?? item.id;
    const items = buckets.get(key) ?? [];
    items.push(item);
    buckets.set(key, items);
  }
  const rows = [...buckets.values()].sort((a, b) => b.length - a.length);
  return (
    <section className="workspace-tool-group">
      <h2>{group.label}</h2>
      {rows.map(items => {
        const item = items[0];
        if (items.length > 1) return <TaskChoices items={items} key={item.task} />;
        return (
          <button type="button" className="workspace-tool-entry workspace-plain-btn" key={item.id}
            title={[item.group, item.label].filter(Boolean).join(' · ')} onClick={item.open}>
            {item.icon}
            <span className="workspace-truncate">{item.label}</span>
            <span className="workspace-truncate workspace-tool-source">{item.group}</span>
            <ArrowUpRight size={16} aria-hidden />
          </button>
        );
      })}
    </section>
  );
}

export function WorkspaceTools(props: ToolProps) {
  const { t } = useTranslation();

  const [query, setQuery] = useState('');
  const [byPlatform, setByPlatform] = useState(false);
  const { visit } = useWorkspace();
  const groups = useWorkspaceTools(props, useWorkspaceCatalog());
  const matches = workspaceQuery(query);
  const visible = groups.map(group => ({
    label: group.label,
    items: group.items.filter(item => matches([item.label, item.group, group.label, ...(item.terms ?? [])]))
      .map(item => ({ ...item, open: () => { visit(item.id); item.open(); } })),
  })).filter(group => group.items.length);
  return (
    <main className="main-content workspace-toolbox">
      <div className="workspace-heading">
        <h1>{t('workspaceUi.tools')}</h1>
        <div className="workspace-segments" role="group" aria-label={t('workspaceUi.tools')}>
          <button type="button" className="workspace-segment" aria-pressed={!byPlatform} onClick={() => setByPlatform(false)}>
            {t('workspaceUi.byTask')}
          </button>
          <button type="button" className="workspace-segment" aria-pressed={byPlatform} onClick={() => setByPlatform(true)}>
            {t('workspaceUi.byPlatform')}
          </button>
        </div>
        <WorkspaceSearch label={t('workspaceUi.findTool')} value={query} onChange={setQuery} />
      </div>
      {visible.length ? byPlatform ? <PlatformChoices sections={visible} /> : (
        <div className="workspace-tool-columns">
          <ToolGroup group={visible[0]} />
          {visible.length > 1 && <div className="workspace-tool-column">
            {visible.slice(1).map(group => <ToolGroup group={group} key={group.label} />)}
          </div>}
        </div>
      ) : (
        <div className="workspace-empty" role="status">
          <h2>{t('workspaceUi.noMatches')}</h2>
          <button type="button" className="btn btn-secondary" onClick={() => setQuery('')}>
            <X size={16} />{t('common.clear')}
          </button>
        </div>
      )}
    </main>
  );
}
