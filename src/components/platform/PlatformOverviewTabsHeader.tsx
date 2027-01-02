import { ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Clock3, FolderOpen, Globe2, Layers, MoreHorizontal, PanelTop, Server } from 'lucide-react';
import { CopilotIcon } from '../icons/CopilotIcon';
import { CodexIcon } from '../icons/CodexIcon';
import { ClaudeIcon } from '../icons/ClaudeIcon';
import { WindsurfIcon } from '../icons/WindsurfIcon';
import { KiroIcon } from '../icons/KiroIcon';
import { CursorIcon } from '../icons/CursorIcon';
import { GrokIcon } from '../icons/GrokIcon';
import { CodebuddyIcon } from '../icons/CodebuddyIcon';
import { QoderIcon } from '../icons/QoderIcon';
import { TraeCnIcon, TraeIcon, TraeSoloCnIcon, TraeSoloIcon } from '../icons/TraeIcon';
import { WorkbuddyIcon } from '../icons/WorkbuddyIcon';
import { MinimaxCodeIcon } from '../icons/MinimaxCodeIcon';
import { ZedIcon } from '../icons/ZedIcon';
import { ZcodeIcon } from '../icons/ZcodeIcon';
import { T3CodeIcon } from '../icons/T3CodeIcon';
import { OrcaIcon } from '../icons/OrcaIcon';
import { GeminiIcon } from '../icons/GeminiIcon';
import { providerOverviewTabs } from './providerOverviewTabs';
import { AccountPageHeader } from './AccountPageHeader';
import { moveMenuFocus } from '../../utils/menuKeyboard';
import { PlatformId } from '../../types/platform';
import {
  findGroupByPlatform,
  resolveGroupChildName,
  usePlatformLayoutStore,
} from '../../stores/usePlatformLayoutStore';
import { getPlatformLabel } from '../../utils/platformMeta';
import { PlatformGroupSwitcher } from './PlatformGroupSwitcher';
import { useRemoteConfigStore } from '../../stores/useRemoteConfigStore';

export type PlatformOverviewTab =
  | 'overview'
  | 'wakeup'
  | 'instances'
  | 'sessions'
  | 'providers'
  | 'proxy'
  | 'quota-history'
  | 'top-layout';
export type PlatformOverviewHeaderId =
  | 'codex'
  | 'claude'
  | 'zed'
  | 'github-copilot'
  | 'windsurf'
  | 'kiro'
  | 'cursor'
  | 'grok'
  | 'codebuddy'
  | 'codebuddy_cn'
  | 'codebuddy_cli'
  | 'qoder'
  | 'qoder_cn'
  | 'zcode'
  | 't3code'
  | 'orca'
  | 'gemini_desktop'
  | 'trae'
  | 'trae_solo'
  | 'trae_cn'
  | 'trae_solo_cn'
  | 'workbuddy'
  | 'workbuddy_ai'
  | 'minimaxcode';

interface PlatformOverviewTabsHeaderProps<T extends string> {
  platform: PlatformOverviewHeaderId;
  active: T;
  onTabChange?: (tab: T) => void;
  tabs?: T[];
  tabPlacement?: Partial<Record<T, 'top' | 'more'>>;
  pageRegistry?: { id: T; label: string; icon: ReactNode }[];
}

interface PlatformOverviewConfig {
  platformLabel: string;
  overviewIcon: ReactNode;
}

interface TabSpec {
  key: string;
  label: string;
  icon: ReactNode;
}

const CONFIGS: Record<PlatformOverviewHeaderId, PlatformOverviewConfig> = {
  codex: {
    platformLabel: 'Codex',
    overviewIcon: <CodexIcon className="tab-icon" />,
  },
  claude: {
    platformLabel: 'Claude',
    overviewIcon: <ClaudeIcon className="tab-icon" />,
  },
  zed: {
    platformLabel: 'Zed',
    overviewIcon: <ZedIcon className="tab-icon" />,
  },
  'github-copilot': {
    platformLabel: 'GitHub Copilot',
    overviewIcon: <CopilotIcon className="tab-icon" size={16} />,
  },
  windsurf: {
    platformLabel: 'Devin',
    overviewIcon: <WindsurfIcon className="tab-icon" />,
  },
  kiro: {
    platformLabel: 'Kiro',
    overviewIcon: <KiroIcon className="tab-icon" />,
  },
  cursor: {
    platformLabel: 'Grok Build',
    overviewIcon: <CursorIcon className="tab-icon" />,
  },
  grok: {
    platformLabel: 'Grok CLI',
    overviewIcon: <GrokIcon className="tab-icon" />,
  },
  codebuddy: {
    platformLabel: 'CodeBuddy',
    overviewIcon: <CodebuddyIcon className="tab-icon" />,
  },
  codebuddy_cli: {
    platformLabel: 'CodeBuddy CLI',
    overviewIcon: <CodebuddyIcon className="tab-icon" />,
  },
  codebuddy_cn: {
    platformLabel: 'WorkBuddy Code CN',
    overviewIcon: <CodebuddyIcon className="tab-icon" />,
  },
  qoder: {
    platformLabel: 'Qoder',
    overviewIcon: <QoderIcon className="tab-icon" />,
  },
  qoder_cn: {
    platformLabel: 'Qoder CN',
    overviewIcon: <QoderIcon className="tab-icon" region="cn" />,
  },
  zcode: {
    platformLabel: 'ZCode',
    overviewIcon: <ZcodeIcon className="tab-icon" />,
  },
  t3code: {
    platformLabel: 'T3 Code',
    overviewIcon: <T3CodeIcon className="tab-icon" />,
  },
  orca: {
    platformLabel: 'Orca',
    overviewIcon: <OrcaIcon size={16} className="tab-icon" />,
  },
  gemini_desktop: {
    platformLabel: 'Gemini',
    overviewIcon: <GeminiIcon size={16} />,
  },
  trae: {
    platformLabel: 'Trae',
    overviewIcon: <TraeIcon className="tab-icon" />,
  },
  trae_solo: {
    platformLabel: 'TraeWork',
    overviewIcon: <TraeSoloIcon className="tab-icon" />,
  },
  trae_cn: {
    platformLabel: 'Trae CN',
    overviewIcon: <TraeCnIcon className="tab-icon" />,
  },
  trae_solo_cn: {
    platformLabel: 'TraeWork CN',
    overviewIcon: <TraeSoloCnIcon className="tab-icon" />,
  },
  workbuddy: {
    platformLabel: 'WorkBuddy',
    overviewIcon: <WorkbuddyIcon className="tab-icon" />,
  },
  workbuddy_ai: {
    platformLabel: 'WorkBuddy AI',
    overviewIcon: <WorkbuddyIcon className="tab-icon" />,
  },
  minimaxcode: {
    platformLabel: 'MiniMax Code',
    overviewIcon: <MinimaxCodeIcon className="tab-icon" />,
  },
};

export function PlatformOverviewTabsHeader<T extends string = PlatformOverviewTab>({
  platform,
  active,
  onTabChange,
  tabs,
  tabPlacement,
  pageRegistry,
}: PlatformOverviewTabsHeaderProps<T>) {
  const { t } = useTranslation();
  const [moreOpen, setMoreOpen] = useState(false);
  const moreRef = useRef<HTMLDivElement | null>(null);
  const { platformGroups } = usePlatformLayoutStore();
  const remoteHiddenPlatformIds = useRemoteConfigStore((state) => state.hiddenPlatformIds);
  const config = CONFIGS[platform];
  const currentPlatformId = platform as PlatformId;
  const remoteHiddenPlatformSet = useMemo(
    () => new Set(remoteHiddenPlatformIds),
    [remoteHiddenPlatformIds],
  );
  const currentGroup = useMemo(
    () => findGroupByPlatform(platformGroups, currentPlatformId),
    [platformGroups, currentPlatformId],
  );
  const switchablePlatforms = useMemo(
    () => {
      const source = currentGroup ? currentGroup.platformIds : [currentPlatformId];
      const visible = source.filter((platformId) =>
        platformId === currentPlatformId || !remoteHiddenPlatformSet.has(platformId),
      );
      return visible.length > 0 ? visible : [currentPlatformId];
    },
    [currentGroup, currentPlatformId, remoteHiddenPlatformSet],
  );
  const currentPlatformLabel = getPlatformLabel(currentPlatformId, t);
  const currentDisplayName = useMemo(
    () =>
      currentGroup
        ? resolveGroupChildName(currentGroup, currentPlatformId, currentPlatformLabel || config.platformLabel)
        : currentPlatformLabel || config.platformLabel,
    [currentGroup, currentPlatformId, currentPlatformLabel, config.platformLabel],
  );
  const switchOptions = useMemo(
    () =>
      switchablePlatforms.map((platformId) => {
        const platformName = currentGroup
          ? resolveGroupChildName(currentGroup, platformId, getPlatformLabel(platformId, t))
          : getPlatformLabel(platformId, t);
        return {
          platformId,
          label: platformName,
        };
      }),
    [switchablePlatforms, currentGroup, t],
  );
  const tabOrder: readonly string[] = tabs?.length ? tabs
    : platform === 'codex' || platform === 'claude' ? ['overview', 'instances'] : providerOverviewTabs(platform);
  const tabLabels: Record<string, TabSpec> = {
    overview: {
      key: 'overview',
      label: t('overview.title', '账号总览'),
      icon: config.overviewIcon,
    },
    wakeup: {
      key: 'wakeup',
      label:
        platform === 'codex'
          ? t('codex.wakeup.tab', '唤醒任务')
          : t('wakeup.title', '唤醒任务'),
      icon: <Clock3 className="tab-icon" />,
    },
    instances: {
      key: 'instances',
      label: t('instances.title', '应用多开'),
      icon: <Layers className="tab-icon" />,
    },
    sessions: {
      key: 'sessions',
      label: t('codex.sessionManager.title', '会话管理'),
      icon: <FolderOpen className="tab-icon" />,
    },
    providers: {
      key: 'providers',
      label: t('codex.modelProviders.tab', '模型供应商'),
      icon: <Server className="tab-icon" />,
    },
    proxy: {
      key: 'proxy',
      label: t('codex.proxy.management'),
      icon: <Globe2 className="tab-icon" />,
    },
    'top-layout': {
      key: 'top-layout',
      label: t('codex.more.topLayoutTitle'),
      icon: <PanelTop className="tab-icon" />,
    },
  };
  const registry = pageRegistry ? Object.fromEntries(pageRegistry.map(page => [page.id, { key: page.id, label: page.label, icon: page.icon }])) : tabLabels;
  const tabSpecs: TabSpec[] = tabOrder.flatMap((tab) => registry[tab] ? [registry[tab]] : []);
  const visibleTabSpecs = tabSpecs.filter((tab) => tabPlacement?.[tab.key as T] !== 'more');
  const moreTabSpecs = tabSpecs.filter((tab) => tabPlacement?.[tab.key as T] === 'more');
  const moreLabel = t('codex.more.title', '更多');
  const activeMore = moreTabSpecs.find(tab => tab.key === active);
  const moreTitle = activeMore ? moreLabel + ' · ' + activeMore.label : moreLabel;
  const hasMoreMenu = moreTabSpecs.length > 0 || platform === 'codex';

  useEffect(() => {
    if (!moreOpen) return;
    {
      const menu = moreRef.current;
      const item = menu?.querySelector<HTMLButtonElement>('.page-more-menu-item.active')
        ?? menu?.querySelector<HTMLButtonElement>('.page-more-menu-item');
      item?.focus();
    }
    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (target && !moreRef.current?.contains(target)) {
        setMoreOpen(false);
      }
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        moreRef.current?.querySelector<HTMLButtonElement>('.page-more-trigger')?.focus();
        setMoreOpen(false);
      }
    };
    document.addEventListener('mousedown', handlePointerDown);
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('mousedown', handlePointerDown);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [moreOpen]);

  return (
    <AccountPageHeader platform={currentPlatformId} navigationClass={platform === 'codex' ? 'codex-page-navigation' : ''}
      pages={onTabChange && tabSpecs.map(tab => ({
        ...tab, active: active === tab.key, open: () => { setMoreOpen(false); onTabChange(tab.key as T); },
      }))}>
      <div className="page-tabs-leading">
        <PlatformGroupSwitcher
          currentPlatformId={currentPlatformId}
          currentLabel={currentDisplayName}
          options={switchOptions}
          currentGroupId={currentGroup?.id ?? null}
        />
      </div>
      {visibleTabSpecs.length > 0 ? (
        <div className="page-tabs filter-tabs">
          {visibleTabSpecs.map((tab) => (
            <button
              key={tab.key}
              data-workspace-tab={tab.key}
              className={`filter-tab${active === tab.key ? ' active' : ''}${tab.key.startsWith('plugin:') ? ' plugin-nav-tab' : ''}`}
              title={tab.label}
              aria-label={tab.label}
              aria-current={active === tab.key ? 'page' : undefined}
              onClick={() => onTabChange?.(tab.key as T)}
            >
              {tab.icon}
              <span>{tab.label}</span>
            </button>
          ))}
        </div>
      ) : null}
      {hasMoreMenu ? (
        <div className="page-tabs-trailing" ref={moreRef}>
          <button
            type="button"
            className={`page-more-trigger${moreOpen ? ' is-open' : ''}${activeMore ? ' is-active' : ''}`}
            aria-label={moreTitle}
            title={moreTitle}
            aria-haspopup="menu"
            aria-expanded={moreOpen}
            disabled={moreTabSpecs.length === 0}
            onClick={() => setMoreOpen((previous) => !previous)}
          >
            <MoreHorizontal size={18} />
            <span>{activeMore ? activeMore.label : moreLabel}</span>
          </button>
          {moreOpen ? (
            <div className="page-more-menu" role="menu" aria-label={moreLabel}
              onKeyDown={event => moveMenuFocus(event, '[role="menuitem"]')}>
              {moreTabSpecs.map((tab) => (
                <button
                  type="button"
                  role="menuitem"
                  key={tab.key}
                  data-workspace-tab={tab.key}
                  className={`page-more-menu-item${active === tab.key ? ' active' : ''}${tab.key.startsWith('plugin:') ? ' plugin-nav-tab' : ''}`}
                  title={tab.label}
                  aria-current={active === tab.key ? 'page' : undefined}
                  onClick={() => {
                    moreRef.current?.querySelector<HTMLButtonElement>('.page-more-trigger')?.focus();
                    onTabChange?.(tab.key as T);
                    setMoreOpen(false);
                  }}
                >
                  {tab.icon}
                  <span>{tab.label}</span>
                </button>
              ))}
            </div>
          ) : null}
        </div>
      ) : (
        <div className="page-tabs-trailing-placeholder" aria-hidden="true" />
      )}
    </AccountPageHeader>
  );
}
