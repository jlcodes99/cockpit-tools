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
import { useSideNavLayoutStore } from '../../stores/useSideNavLayoutStore';
import { useRemoteConfigStore } from '../../stores/useRemoteConfigStore';
import {
  LOCAL_ENVIRONMENT_ID,
  REMOTE_SUPPORTED_PLATFORMS,
  useRemoteEnvironmentStore,
} from '../../stores/useRemoteEnvironmentStore';
import { getPlatformLabel } from '../../utils/platformMeta';
import { partitionSideNavEntries, resolveClassicPlatformSections } from '../../utils/sideNavPlatformEntries';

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

// Both the sidebar and extension pages consume the resolved menu, including
// independently positioned children in the classic layout.
export function useSideNavEntries(sponsorEntryVisible = false) {
  const { t } = useTranslation();
  const sideNavLayoutMode = useSideNavLayoutStore((state) => state.mode);
  const classicPlatformSections = useSideNavLayoutStore((state) => state.classicPlatformSections);
  const isClassicLayout = sideNavLayoutMode === 'classic';
  const {
    orderedEntryIds,
    hiddenEntryIds,
    sidebarEntryIds,
    platformGroups,
    apiRelaySidebarVisible,
    apiRelayEntryOrder,
  } = usePlatformLayoutStore();
  const remoteHiddenPlatformIds = useRemoteConfigStore((state) => state.hiddenPlatformIds);
  const activeEnvironmentId = useRemoteEnvironmentStore((state) => state.activeEnvironmentId);
  const isRemoteEnvironment = activeEnvironmentId !== LOCAL_ENVIRONMENT_ID;

  const hiddenSet = useMemo(() => new Set(hiddenEntryIds), [hiddenEntryIds]);
  const sidebarSet = useMemo(() => new Set(sidebarEntryIds), [sidebarEntryIds]);
  const remoteHiddenPlatformSet = useMemo(
    () => new Set(remoteHiddenPlatformIds),
    [remoteHiddenPlatformIds],
  );
  const isPlatformAvailable = useCallback(
    (platformId: PlatformId) =>
      isMenuVisiblePlatform(platformId) && !remoteHiddenPlatformSet.has(platformId),
    [remoteHiddenPlatformSet],
  );
  const apiRelayEntryVisible = sponsorEntryVisible && apiRelaySidebarVisible;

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
    const insertIndex = Math.max(0, Math.min(apiRelayEntryOrder, result.length));
    result.splice(insertIndex, 0, {
      id: API_RELAY_LAYOUT_ENTRY_ID,
      kind: 'api-relay',
      label: t('nav.apiRelay', '中转站'),
      hidden: false,
      targetPlatformId: null,
      platformIds: [],
      group: null,
    });
    return result;
  }, [
    apiRelayEntryOrder,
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
      if (!isClassicLayout && !sidebarSet.has(id)) continue;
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
  }), [orderedEntries, isClassicLayout, sidebarSet, t]);

  const { sidebar: sidebarMenuEntries, more: classicMoreEntries } = useMemo(() => {
    const legacy = partitionSideNavEntries(orderedEntriesWithChildren, sidebarSet, sideNavLayoutMode);
    if (!isClassicLayout) return legacy;

    const platformEntries = orderedEntriesWithChildren.filter((entry) => entry.kind === 'platform');
    const byId = new Map<string, SideNavEntry>(platformEntries.map((entry) => [entry.id, entry]));
    const sections = resolveClassicPlatformSections([...byId.keys()], sidebarSet, classicPlatformSections);
    const resolve = (ids: string[]) => ids.flatMap((id) => {
      const entry = byId.get(id);
      return entry ? [entry] : [];
    });
    const sidebar = resolve(sections.sidebar);
    const relayIndex = legacy.sidebar.findIndex((entry) => entry.kind === 'api-relay');
    if (relayIndex >= 0) sidebar.splice(relayIndex, 0, legacy.sidebar[relayIndex]);
    return { sidebar, more: resolve(sections.more) };
  }, [orderedEntriesWithChildren, sidebarSet, sideNavLayoutMode, isClassicLayout, classicPlatformSections]);

  const sidebarMenuEntryIdSet = useMemo(
    () => new Set(sidebarMenuEntries.map((entry) => entry.id)),
    [sidebarMenuEntries],
  );
  const sidebarMenuPlatformIdSet = useMemo(
    () => new Set(
      sidebarMenuEntries
        .map((entry) => entry.targetPlatformId)
        .filter((platformId): platformId is PlatformId => !!platformId),
    ),
    [sidebarMenuEntries],
  );

  const moreMenuEntries = useMemo<SideNavEntry[]>(
    () => {
      if (isClassicLayout) {
        return classicMoreEntries;
      }

      return orderedEntries
        .map((entry) => {
          if (entry.kind === 'api-relay') {
            return sidebarMenuEntryIdSet.has(entry.id) ? null : entry;
          }
          const remainingPlatformIds = entry.platformIds.filter(
            (platformId) => !sidebarMenuPlatformIdSet.has(platformId),
          );
          if (remainingPlatformIds.length === 0) {
            return null;
          }
          const resolvedTargetPlatformId = entry.targetPlatformId && remainingPlatformIds.includes(entry.targetPlatformId)
            ? entry.targetPlatformId
            : remainingPlatformIds[0];
          return {
            ...entry,
            targetPlatformId: resolvedTargetPlatformId,
            platformIds: remainingPlatformIds,
          };
        })
        .filter((entry): entry is SideNavEntry => !!entry);
    },
    [isClassicLayout, classicMoreEntries, orderedEntries, sidebarMenuEntryIdSet, sidebarMenuPlatformIdSet],
  );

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
      sidebarMenuEntries: remoteSidebarEntries,
      moreMenuEntries: [],
      sidebarMenuEntryIdSet: new Set(remoteSidebarEntries.map((entry) => entry.id)),
    };
  }

  return { platformGroups, sidebarMenuEntries, moreMenuEntries, sidebarMenuEntryIdSet };
}
