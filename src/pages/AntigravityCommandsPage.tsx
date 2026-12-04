import { OverviewTabsHeader } from '../components/OverviewTabsHeader';
import { PlatformCommandPanel } from '../components/platform/PlatformCommandPanel';
import type { Page } from '../types/navigation';

export default function AntigravityCommandsPage({ onNavigate }: { onNavigate: (page: Page) => void }) {
  return (
    <main className="main-content accounts-page">
      <OverviewTabsHeader active="antigravity-commands" onNavigate={onNavigate}
        onOpenManual={() => onNavigate('manual')} subtitle="" />
      <PlatformCommandPanel platform="antigravity" />
    </main>
  );
}
