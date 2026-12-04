import { PlatformOverviewTabsHeader } from './platform/PlatformOverviewTabsHeader';

export function ZedOverviewTabsHeader({ active, onTabChange }: {
  active: 'overview' | 'commands';
  onTabChange: (tab: 'overview' | 'commands') => void;
}) {
  return <PlatformOverviewTabsHeader platform="zed" active={active} onTabChange={onTabChange} tabs={['overview']} />;
}
