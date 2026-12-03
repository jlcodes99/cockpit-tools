import type { SideNavLayoutMode } from '../stores/useSideNavLayoutStore';

export const CLASSIC_SIDEBAR_PLATFORM_LIMIT = 6;

export interface ClassicPlatformSections {
  sidebar: string[];
  more: string[];
}

export function readClassicPlatformSections(value: string | null): ClassicPlatformSections | null {
  try {
    const data = JSON.parse(value ?? 'null');
    if (Array.isArray(data?.sidebar) && data.sidebar.every((id: unknown) => typeof id === 'string')
      && Array.isArray(data?.more) && data.more.every((id: unknown) => typeof id === 'string')) {
      return { sidebar: data.sidebar, more: data.more };
    }
  } catch {
    // The platform layout can still be derived from the existing selections.
  }
  return null;
}

export function resolveClassicPlatformSections(
  availableIds: readonly string[],
  pinnedIds: ReadonlySet<string>,
  saved: ClassicPlatformSections | null,
): ClassicPlatformSections {
  const available = new Set(availableIds);
  const pinned = saved?.sidebar ?? availableIds.filter((id) => pinnedIds.has(id));
  const sidebar = Array.from(new Set(pinned.filter((id) => available.has(id))))
    .slice(0, CLASSIC_SIDEBAR_PLATFORM_LIMIT);
  const sidebarSet = new Set(sidebar);
  const more = Array.from(new Set([...(saved?.more ?? []), ...availableIds]))
    .filter((id) => available.has(id) && !sidebarSet.has(id));
  return { sidebar, more };
}

export function moveClassicPlatformEntry(
  sections: ClassicPlatformSections,
  id: string,
  section: keyof ClassicPlatformSections,
  index: number,
): ClassicPlatformSections {
  const sidebar = sections.sidebar.filter((entryId) => entryId !== id);
  const more = sections.more.filter((entryId) => entryId !== id);
  if (section === 'sidebar') {
    sidebar.splice(Math.min(index, CLASSIC_SIDEBAR_PLATFORM_LIMIT - 1), 0, id);
    more.unshift(...sidebar.splice(CLASSIC_SIDEBAR_PLATFORM_LIMIT));
  } else {
    more.splice(index, 0, id);
  }
  return { sidebar, more };
}

export function partitionSideNavEntries<T extends { id: string; kind: 'platform' | 'api-relay' }>(
  entries: readonly T[],
  pinnedIds: ReadonlySet<string>,
  mode: SideNavLayoutMode,
): { sidebar: T[]; more: T[] } {
  const sidebar: T[] = [];
  const more: T[] = [];
  let platformCount = 0;

  for (const entry of entries) {
    if (entry.kind === 'api-relay') {
      sidebar.push(entry);
    } else if (pinnedIds.has(entry.id) && (mode !== 'classic' || platformCount < CLASSIC_SIDEBAR_PLATFORM_LIMIT)) {
      sidebar.push(entry);
      platformCount += 1;
    } else {
      more.push(entry);
    }
  }

  return { sidebar, more };
}
