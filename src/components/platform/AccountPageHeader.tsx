import { useTranslation } from 'react-i18next';
import { useInterfaceLayout } from '../layout/InterfaceLayout';
import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { focusWorkspaceTab } from '../workspace/workspaceShortcuts';
import { ManualHelpIconButton } from '../ManualHelpIconButton';
import type { PlatformId } from '../../types/platform';
import { LOCAL_ENVIRONMENT_ID, useRemoteEnvironmentStore } from '../../stores/useRemoteEnvironmentStore';
import { WorkspacePlatformTools, useWorkspacePageLinks, useWorkspaceVisit, type WorkspaceLink } from '../workspace/WorkspaceProvider';

interface Props {
  children: ReactNode;
  onOpenManual?: () => void;
  navigationClass?: string;
  platform?: PlatformId;
  pages?: WorkspaceLink[];
}

// Register the same keyboard destinations without adding the workspace pin controls.
function ClassicPageLinks({ platform, pages }: { platform: PlatformId; pages?: WorkspaceLink[] }) {
  useWorkspacePageLinks(platform, pages);
  return null;
}

export function AccountPageHeader({ children, platform, pages, onOpenManual, navigationClass = '' }: Props) {
  const { t } = useTranslation();
  const { classic } = useInterfaceLayout();
  const visit = useWorkspaceVisit();
  const remote = useRemoteEnvironmentStore(state => state.activeEnvironmentId !== LOCAL_ENVIRONMENT_ID);
  const header = useRef<HTMLElement>(null);
  const activeKey = pages?.find(page => page.active)?.key;
  useLayoutEffect(() => {
    if (!activeKey) return;
    const tabs = header.current?.querySelector<HTMLElement>('.page-tabs');
    const active = tabs?.querySelector<HTMLElement>('[aria-current="page"]');
    if (!tabs || !active || tabs.scrollWidth <= tabs.clientWidth) return;
    const box = tabs.getBoundingClientRect();
    const item = active.getBoundingClientRect();
    if (item.left < box.left) tabs.scrollLeft += item.left - box.left;
    else if (item.right > box.right) tabs.scrollLeft += item.right - box.right;
  }, [activeKey, classic]);
  return (
    <header className={'account-page-header ' + (classic ? 'classic-account-header' : 'workspace-platform-header')}
      ref={header} onKeyDown={focusWorkspaceTab}
      onClick={event => {
        const key = (event.target as Element).closest<HTMLElement>('[data-workspace-tab]')?.dataset.workspaceTab;
        if (platform && key && pages?.some(link => link.key === key && !link.active)) visit?.(platform + ':' + key);
      }}>
      {classic && (
        <div className="page-top-strip">
          <div className="page-top-strip-left">
            <span className="page-top-strip-label">{t('settings.general.accountManagement')}</span>
            {!remote && <ManualHelpIconButton book className="platform-header-help" onClick={onOpenManual} />}
          </div>
        </div>
      )}
      <div className={['page-tabs-row', classic && 'page-tabs-center', 'page-tabs-row-with-leading', navigationClass].filter(Boolean).join(' ')}>
        {children}
        {classic
          ? platform && <ClassicPageLinks platform={platform} pages={pages} />
          : <div className="workspace-platform-utilities">
              {platform && <WorkspacePlatformTools platform={platform} pages={pages} />}
              {!remote && <ManualHelpIconButton book className="workspace-icon-btn" onClick={onOpenManual} />}
            </div>}
      </div>
    </header>
  );
}
