import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { WORKSPACE_PINS_KEY } from '../../utils/durableUiSettings';
import { partitionWorkspaceCatalog, pinsWithRelayPosition, readWorkspacePins, workspaceCatalog } from '../workspace/workspaceNavigation';
import { useCallback, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { isMenuVisiblePlatform, type PlatformId } from '../../types/platform';
import {
  API_RELAY_LAYOUT_ENTRY_ID,
  type ApiRelayLayoutEntryId,
  makePlatformEntryId,
  resolveGroupChildIcon,
  resolveGroupChildName,
  parseGroupEntryId,
  parsePlatformEntryId,
  type PlatformLayoutEntryId,
  type PlatformLayoutGroup,
  resolveEntryDefaultPlatformId,
  usePlatformLayoutStore,
} from '../../stores/usePlatformLayoutStore';
import { useRemoteConfigStore } from '../../stores/useRemoteConfigStore';
import {
  LOCAL_ENVIRONMENT_ID,
  REMOTE_SUPPORTED_PLATFORMS,
  useRemoteEnvironmentStore,
} from '../../stores/useRemoteEnvironmentStore';
import { getPlatformLabel } from '../../utils/platformLabel';
import { readClassicPlatformSections } from '../../utils/sideNavPlatformEntries';

export type SideNavEntryId = PlatformLayoutEntryId | ApiRelayLayoutEntryId;

export interface SideNavEntry {
  id: SideNavEntryId;
  kind: 'platform' | 'api-relay';
  label: string;
  hidden: boolean;
  targetPlatformId: PlatformId | null;
  platformIds: PlatformId[];
  group: PlatformLayoutGroup | null;
  childIcon?: ReturnType<typeof resolveGroupChildIcon>;
}

export function useSideNavEntries(sponsorEntryVisible = false) {
  const storedPins = useDurableUiSetting(WORKSPACE_PINS_KEY);
  const oldSections = useDurableUiSetting('agtools.side_nav.classic_platform_sections.v1');
  const oldLayout = useDurableUiSetting('agtools.side_nav.layout.v1');
  const { t } = useTranslation();
  const {
    orderedEntryIds,
    hiddenEntryIds,
    sidebarEntryIds,
    sidebarPlatformIds,
    platformGroups,
    apiRelaySidebarVisible,
    apiRelayDashboardVisible,
    apiRelayEntryOrder,
  } = usePlatformLayoutStore();
  const remoteHiddenPlatformIds = useRemoteConfigStore((state) => state.hiddenPlatformIds);
  const activeEnvironmentId = useRemoteEnvironmentStore((state) => state.activeEnvironmentId);
  const isRemoteEnvironment = activeEnvironmentId !== LOCAL_ENVIRONMENT_ID;

  const hiddenSet = useMemo(() => new Set(hiddenEntryIds), [hiddenEntryIds]);
  const sidebarSet = useMemo(() => new Set<string>(sidebarEntryIds), [sidebarEntryIds]);
  const remoteHiddenPlatformSet = useMemo(
    () => new Set(remoteHiddenPlatformIds),
    [remoteHiddenPlatformIds],
  );
  const isPlatformAvailable = useCallback(
    (platformId: PlatformId) =>
      isMenuVisiblePlatform(platformId) && !remoteHiddenPlatformSet.has(platformId),
    [remoteHiddenPlatformSet],
  );
  const apiRelayEntryVisible = sponsorEntryVisible && (apiRelaySidebarVisible || apiRelayDashboardVisible);

  const orderedEntries = useMemo<SideNavEntry[]>(() => {
    const platformEntries: SideNavEntry[] = orderedEntryIds
      .map<SideNavEntry | null>((entryId) => {
        const platformId = parsePlatformEntryId(entryId);
        if (platformId) {
          if (!isPlatformAvailable(platformId)) {
            return null;
          }
          return {
            id: entryId,
            kind: 'platform' as const,
            label: getPlatformLabel(platformId, t),
            hidden: hiddenSet.has(entryId),
            targetPlatformId: platformId,
            platformIds: [platformId],
            group: null,
          };
        }

        const groupId = parseGroupEntryId(entryId);
        if (!groupId) {
          return null;
        }
        const group = platformGroups.find((item) => item.id === groupId);
        if (!group) {
          return null;
        }

        const visiblePlatformIds = group.platformIds.filter(isPlatformAvailable);
        if (visiblePlatformIds.length === 0) {
          return null;
        }

        const resolvedTargetPlatformId = resolveEntryDefaultPlatformId(entryId, platformGroups);
        const targetPlatformId = resolvedTargetPlatformId && visiblePlatformIds.includes(resolvedTargetPlatformId)
          ? resolvedTargetPlatformId
          : visiblePlatformIds[0];
        if (!targetPlatformId) {
          return null;
        }

        return {
          id: entryId,
          kind: 'platform' as const,
          label: group.name,
          hidden: hiddenSet.has(entryId),
          targetPlatformId,
          platformIds: visiblePlatformIds,
          group,
        };
      })
      .filter((entry): entry is SideNavEntry => !!entry);

    if (!apiRelayEntryVisible) {
      return platformEntries;
    }

    const result = [...platformEntries];
    const preceding = new Set(orderedEntryIds.slice(0, apiRelayEntryOrder));
    const insertIndex = result.filter(entry => entry.id !== API_RELAY_LAYOUT_ENTRY_ID && preceding.has(entry.id)).length;
    result.splice(insertIndex, 0, {
      id: API_RELAY_LAYOUT_ENTRY_ID,
      kind: 'api-relay',
      label: t('nav.apiRelay', '中转站'),
      hidden: !apiRelayDashboardVisible,
      targetPlatformId: null,
      platformIds: [],
      group: null,
    });
    return result;
  }, [
    apiRelayEntryOrder,
    apiRelayDashboardVisible,
    apiRelayEntryVisible,
    orderedEntryIds,
    platformGroups,
    hiddenSet,
    isPlatformAvailable,
    t,
  ]);

  const orderedEntriesWithChildren = useMemo(() => orderedEntries.flatMap((entry) => {
    const items = [entry];
    const group = entry.group;
    if (!group) return items;

    for (const platformId of entry.platformIds) {
      const id = makePlatformEntryId(platformId);
      items.push({
        id,
        kind: 'platform',
        label: resolveGroupChildName(group, platformId, getPlatformLabel(platformId, t)),
        hidden: entry.hidden,
        targetPlatformId: platformId,
        platformIds: [platformId],
        group: null,
        childIcon: resolveGroupChildIcon(group, platformId),
      });
    }
    return items;
  }), [orderedEntries, t]);

  // Only read the old section choices for installations without a saved pin list.
  const pins = useMemo(() => {
    if (storedPins !== null) return readWorkspacePins(storedPins, sidebarPlatformIds);
    const inherited = oldLayout !== 'original' && readClassicPlatformSections(oldSections);
    const selected = inherited ? inherited.sidebar : orderedEntriesWithChildren
      .filter(entry => entry.kind === 'platform' && sidebarSet.has(entry.id)).map(entry => entry.id);
    const byEntry = new Map<string, PlatformId | undefined>(
      orderedEntriesWithChildren.map(entry => [entry.id, entry.targetPlatformId ?? undefined]),
    );
    return [...new Set(selected.flatMap(id => byEntry.get(id) ?? []))];
  }, [storedPins, oldLayout, oldSections, orderedEntriesWithChildren, sidebarSet, sidebarPlatformIds]);

  const rankedPins = useMemo(() => pinsWithRelayPosition(pins, orderedEntriesWithChildren), [pins, orderedEntriesWithChildren]);
  const { sidebarMenuEntries, moreMenuEntries } = useMemo(() => {
    const { pinned, others } = partitionWorkspaceCatalog(workspaceCatalog(orderedEntriesWithChildren), pins);
    const relay = orderedEntriesWithChildren.find(item => item.kind === 'api-relay');
    const sidebarMenuEntries = pinned.map(item => item.entry);
    // Keep the original layout order after removing group headings and pinned children.
    const unpinned = new Set(others.map(item => item.entry));
    if (relay && !apiRelaySidebarVisible) unpinned.add(relay);
    const moreMenuEntries = orderedEntriesWithChildren.filter(entry => unpinned.has(entry));
    if (relay && apiRelaySidebarVisible) {
      const before = rankedPins.slice(0, rankedPins.indexOf('api-relay'));
      const index = pinned.filter(item => before.includes(item.id)).length;
      sidebarMenuEntries.splice(index, 0, relay);
    }
    return { sidebarMenuEntries, moreMenuEntries };
  }, [orderedEntriesWithChildren, pins, rankedPins, apiRelaySidebarVisible]);

  const remoteSidebarEntries = useMemo<SideNavEntry[]>(() => {
    if (!isRemoteEnvironment) return [];
    return REMOTE_SUPPORTED_PLATFORMS.map((platformId) => ({
      id: makePlatformEntryId(platformId),
      kind: 'platform' as const,
      label: getPlatformLabel(platformId, t),
      hidden: false,
      targetPlatformId: platformId,
      platformIds: [platformId],
      group: null,
    }));
  }, [isRemoteEnvironment, t]);

  if (isRemoteEnvironment) {
    return {
      platformGroups,
      pins,
      dashboardEntries: remoteSidebarEntries,
      catalogEntries: remoteSidebarEntries,
      sidebarMenuEntries: remoteSidebarEntries,
      moreMenuEntries: [],
    };
  }

  return { platformGroups, pins: rankedPins, dashboardEntries: orderedEntries, catalogEntries: orderedEntriesWithChildren, sidebarMenuEntries, moreMenuEntries };
}
