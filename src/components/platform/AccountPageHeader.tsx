import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { focusWorkspaceTab } from '../workspace/workspaceShortcuts';
import { ManualHelpIconButton } from '../ManualHelpIconButton';
import type { PlatformId } from '../../types/platform';
import { LOCAL_ENVIRONMENT_ID, useRemoteEnvironmentStore } from '../../stores/useRemoteEnvironmentStore';
import { WorkspacePlatformTools, useWorkspaceVisit, type WorkspaceLink } from '../workspace/WorkspaceProvider';

interface Props {
  children: ReactNode;
  onOpenManual?: () => void;
  navigationClass?: string;
  platform?: PlatformId;
  pages?: WorkspaceLink[];
}

export function AccountPageHeader({ children, platform, pages, onOpenManual, navigationClass = '' }: Props) {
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
  }, [activeKey]);
  return (
    <header className="account-page-header workspace-platform-header" ref={header} onKeyDown={focusWorkspaceTab}
      onClick={event => {
        const key = (event.target as Element).closest<HTMLElement>('[data-workspace-tab]')?.dataset.workspaceTab;
        if (platform && key && pages?.some(link => link.key === key && !link.active)) visit?.(platform + ':' + key);
      }}>
      <div className={`page-tabs-row page-tabs-row-with-leading ${navigationClass}`.trim()}>
        {children}
        <div className="workspace-platform-utilities">
          {platform && <WorkspacePlatformTools platform={platform} pages={pages} />}
          {!remote && <ManualHelpIconButton book className="workspace-icon-btn" onClick={onOpenManual} />}
        </div>
      </div>
    </header>
  );
}
