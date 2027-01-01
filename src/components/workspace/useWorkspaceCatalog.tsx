import { useMemo } from 'react';
import { useSponsorStore } from '../../stores/useSponsorStore';
import { LOCAL_ENVIRONMENT_ID, useRemoteEnvironmentStore } from '../../stores/useRemoteEnvironmentStore';
import { renderPlatformIcon } from '../../utils/platformMeta';
import apiKeyFunIcon from '../../assets/icons/apikey-fun.png';
import { resolveEntryPlatformIds, usePlatformLayoutStore } from '../../stores/usePlatformLayoutStore';
import { useSideNavEntries, type SideNavEntry } from '../layout/useSideNavEntries';
import { useWorkspace, useWorkspacePins } from './WorkspaceProvider';
import { type WorkspaceDestinationId, moveWorkspacePin, relayLayoutPosition, workspaceCatalog } from './workspaceNavigation';

export type WorkspacePlatform = ReturnType<typeof workspaceCatalog>[number];

type RelayDestination = { id: 'api-relay'; entry: SideNavEntry; page: 'api-relay'; group: string };
export type WorkspaceDestination = WorkspacePlatform | RelayDestination;

export function WorkspaceIcon({ platform, size = 18 }: { platform: WorkspaceDestination; size?: number }) {
  if (platform.id === 'api-relay') return <img width={size} height={size} src={apiKeyFunIcon} alt="" />;
  const child = platform.entry.childIcon;
  return child?.iconKind === 'custom' && child.iconCustomDataUrl
    ? <img src={child.iconCustomDataUrl} alt="" width={size} height={size} />
    : renderPlatformIcon(child?.iconPlatformId ?? platform.id, size);
}

export function useWorkspaceCatalog() {
  const { save } = useWorkspace();
  const sponsorVisible = useSponsorStore(state => Boolean(state.state.sponsorModule));
  const remote = useRemoteEnvironmentStore(state => state.activeEnvironmentId !== LOCAL_ENVIRONMENT_ID);
  const { catalogEntries, sidebarMenuEntries, moreMenuEntries, pins } = useSideNavEntries(sponsorVisible);
  const { pinKey, togglePin: togglePlatformPin } = useWorkspacePins(pins);
  const catalog = useMemo(() => workspaceCatalog(catalogEntries), [catalogEntries]);
  const setRelayPinned = usePlatformLayoutStore(state => state.setApiRelaySidebarVisible);
  const relay = catalogEntries.find(item => item.kind === 'api-relay');
  const relayDestination: RelayDestination | undefined = relay &&
    { id: 'api-relay', entry: relay, page: 'api-relay', group: 'APIKEY.FUN' };
  const byEntry = new Map<SideNavEntry, WorkspaceDestination>(catalog.map(item => [item.entry, item]));
  if (relayDestination) byEntry.set(relayDestination.entry, relayDestination);
  const destinations = (entries: SideNavEntry[]) => entries.flatMap(entry => byEntry.get(entry) ?? []);
  const favorites = destinations(sidebarMenuEntries);
  const remaining = destinations(moreMenuEntries);
  const isPlatform = (item: WorkspaceDestination): item is WorkspacePlatform => item.id !== 'api-relay';
  const pinned = favorites.filter(isPlatform);
  const others = remaining.filter(isPlatform);
  const togglePin = (id: WorkspaceDestinationId) =>
    id === 'api-relay' ? setRelayPinned(!favorites.some(item => item.id === 'api-relay')) : togglePlatformPin(id);
  const movePin = (id: WorkspaceDestinationId, adjacentId: WorkspaceDestinationId) => {
    const next = moveWorkspacePin(pins, id, adjacentId);
    save(pinKey, JSON.stringify(next));
    if (id === 'api-relay' || adjacentId === 'api-relay') {
      const layout = usePlatformLayoutStore.getState();
      const rows = layout.orderedEntryIds.map(key => resolveEntryPlatformIds(key, layout.platformGroups));
      layout.setApiRelayEntryOrder(relayLayoutPosition(next, rows));
    }
  };
  return {
    catalog, pinned, others, togglePin, movePin, remote, relay, favorites, remaining,
  };
}
