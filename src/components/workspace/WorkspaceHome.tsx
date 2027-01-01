import { ClassicDashboard } from '../layout/ClassicDashboard';
import { useInterfaceLayout } from '../layout/InterfaceLayout';
import './workspaceHome.css';
import type { ReactNode } from 'react';
import { BookOpen, Eye, EyeOff, Loader2, SlidersHorizontal } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { Page } from '../../types/navigation';
import type { PlatformId } from '../../types/platform';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { persistPrivacyModeEnabled } from '../../utils/privacy';
import { AnnouncementCenter } from '../AnnouncementCenter';
import { useWorkspace } from './WorkspaceProvider';
import { WorkspaceMark } from './WorkspaceMark';
import { WorkspaceRelay } from './WorkspaceRelay';
import { WorkspaceOverview } from './WorkspaceOverview';
import { WorkspaceAccounts } from './WorkspaceAccounts';
import { WorkspaceDirectory } from './WorkspaceDirectory';
import type { WorkspaceAccount } from './workspaceAccountModel';
import type { WorkspaceCodexService } from './useWorkspaceCodexService';

export interface WorkspaceHomeProps {
  accounts: WorkspaceAccount[];
  totalAccounts?: number;
  codexService?: WorkspaceCodexService;
  platformCounts: Record<PlatformId, number>;
  pending: PlatformId[];
  unavailable: PlatformId[];
  mask: (identity: string) => string;
  privacy: boolean;
  onNavigate: (page: Page) => void;
  onOpenLayout: () => void;
  renderPlatform: (id: PlatformId, hide?: ReactNode) => ReactNode;
  relayVisible: boolean;
}

export function WorkspaceHome(props: WorkspaceHomeProps) {
  const { t } = useTranslation();
  // Re-project the same platform badges immediately when the shared style changes.
  useDurableUiSetting('agtools.codex_plan_badge_style');
  const { view, setView, platform, setPlatform, showAccounts, requestGuide, visit } = useWorkspace();
  const { privacy, pending, onNavigate } = props;
  const { classic } = useInterfaceLayout();
  if (classic && view === 'home') return <ClassicDashboard {...props} />;
  const privacyLabel = t(privacy ? 'privacy.showSensitive' : 'privacy.hideSensitive');
  const directory = view === 'platforms';
  const starting = view === 'home' && !pending.length && !props.unavailable.length && !props.accounts.length
    && !props.codexService?.current;
  return (
    <>
      <header className="workspace-heading">
        <h1>{t(directory ? 'workspaceUi.platforms' : view === 'accounts' ? 'workspaceUi.library' : 'workspaceUi.home')}</h1>
        {pending.length > 0 && <span className="workspace-loading" role="status" title={t('common.loading')}>
          <Loader2 size={15} className="spin" /><span className="workspace-truncate">{t('common.loading')}</span>
        </span>}
        <div className="workspace-heading-actions">
          {directory && (
            <button type="button" className="workspace-plain-btn" title={t('platformLayout.title')}
              aria-label={t('platformLayout.title')} onClick={props.onOpenLayout}>
              <SlidersHorizontal size={16} /><span className="workspace-truncate">{t('platformLayout.title')}</span>
            </button>
          )}
          <button type="button" className="workspace-icon-btn" title={privacyLabel} aria-label={privacyLabel}
            aria-pressed={privacy} onClick={() => persistPrivacyModeEnabled(!privacy)}>
            {privacy ? <EyeOff size={17} /> : <Eye size={17} />}
          </button>
          <AnnouncementCenter onNavigate={onNavigate} variant="inline" trigger="icon" />
        </div>
      </header>
      {starting && props.relayVisible && (
        <section className="workspace-flight" aria-label={t('nav.apiRelay')}>
          <WorkspaceRelay preview open={() => { visit('api-relay'); onNavigate('api-relay'); }} />
        </section>
      )}
      {starting && (
        <section className="workspace-first-account">
          <WorkspaceMark size={48} />
          <div>
            <h2>{t('workspaceUi.firstAccount')}</h2>
            <p>{t('workspaceUi.start')}</p>
          </div>
          <button type="button" className="workspace-plain-btn" onClick={() => requestGuide(true)}
            title={t('workspaceUi.replay')}>
            <BookOpen size={16} /><span className="workspace-truncate">{t('workspaceUi.replay')}</span>
          </button>
        </section>
      )}
      {directory || starting ? (
        <WorkspaceDirectory {...props} onViewAccounts={showAccounts} starting={starting} />
      ) : view === 'home' ? <WorkspaceOverview {...props} /> : (
        <WorkspaceAccounts {...props} platform={platform} setPlatform={setPlatform}
          onBrowse={() => setView('platforms')} />
      )}
    </>
  );
}
