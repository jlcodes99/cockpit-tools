import type { WorkspaceLink } from './WorkspaceProvider';
import type { Page } from '../../types/navigation';
import { PLATFORM_PAGE_MAP, type PlatformId } from '../../types/platform';
import type { SideNavEntry } from '../layout/useSideNavEntries';

export type WorkspaceDestinationId = PlatformId | 'api-relay';

// The relay has its own persisted visibility flag. Its optional pin-list entry
// stores only its position, including when the sponsor configuration is offline.
export function pinsWithRelayPosition(pins: string[], entries: readonly SideNavEntry[]) {
  if (pins.includes('api-relay')) return pins;
  const index = entries.findIndex(item => item.kind === 'api-relay');
  if (index < 0) return pins;
  const before = new Set(entries.slice(0, index).flatMap(item => item.platformIds));
  const result = [...pins];
  result.splice(pins.filter(id => before.has(id as PlatformId)).length, 0, 'api-relay');
  return result;
}

// A layout drag moves only the affected pins, preserving unrelated custom
// order and the saved slots of platforms unavailable on this computer.
export function moveLayoutPins(pins: string[], blocks: string[][], from: number, to: number) {
  if (from === to) return pins;
  const moving = new Set(blocks[from]);
  const selected = pins.filter(id => moving.has(id));
  if (!selected.length) return pins;
  const rest = pins.filter(id => !moving.has(id));
  const forward = from < to;
  const crossed = forward ? blocks.slice(from + 1, to + 1).reverse() : blocks.slice(to, from);
  const anchor = crossed.flatMap(ids => forward ? [...ids].reverse() : ids).find(id => rest.includes(id));
  if (!anchor) return pins;
  const at = rest.indexOf(anchor) + Number(forward);
  rest.splice(at, 0, ...selected);
  return rest;
}

// Layout rows can represent a group. The pin list keeps the precise order of
// its children while the layout editor places the relay beside the whole group.
export function relayLayoutPosition(pins: readonly string[], groups: readonly string[][]) {
  const index = pins.indexOf('api-relay');
  if (index <= 0) return 0;
  for (let i = index - 1; i >= 0; i--) {
    const row = groups.findIndex(ids => ids.includes(pins[i]));
    if (row >= 0) return row + 1;
  }
  return 0;
}

export function workspacePlatform(page: Page): PlatformId | undefined {
  switch (page) {
    case 'instances':
    case 'wakeup':
    case 'verification':
    case 'antigravity-usage':
    case 'antigravity-forecast':
    case 'overview':
      return 'antigravity';
    case 'claude-cli':
      return 'claude_manager';
    default:
      return (Object.keys(PLATFORM_PAGE_MAP) as PlatformId[]).find(id => PLATFORM_PAGE_MAP[id] === page);
  }
}

export function workspacePageTargets(
  page: Page,
  group: string,
  links: ReadonlyMap<PlatformId | 'settings', readonly WorkspaceLink[]>,
) {
  const scope = page === 'settings' ? 'settings' : workspacePlatform(page);
  const pages = scope ? links.get(scope) : undefined;
  return (pages ?? []).map(({ key, ...link }) => ({ ...link, group, id: scope + ':' + key, terms: [key] }));
}

export function workspaceCatalog(entries: readonly SideNavEntry[]) {
  const byPlatform = new Map<PlatformId, SideNavEntry>();
  const groups = new Map<PlatformId, string>();
  for (const entry of entries) {
    if (entry.group) {
      for (const id of entry.platformIds) groups.set(id, entry.label);
    } else if (entry.targetPlatformId) {
      byPlatform.set(entry.targetPlatformId, entry);
    }
  }
  return [...byPlatform].map(([id, entry]) => ({
    id, entry, page: PLATFORM_PAGE_MAP[id], group: groups.get(id),
  }));
}

export function readWorkspacePins(raw: string | null, defaults: readonly PlatformId[] = []): string[] {
  if (raw !== null) {
    try {
      const value: unknown = JSON.parse(raw);
      if (Array.isArray(value) && value.every(id => typeof id === 'string')) return [...new Set<string>(value)];
    } catch {
      // A damaged value only affects pins. Leave the stored value untouched.
    }
  }
  return [...defaults];
}

export function partitionWorkspaceCatalog(catalog: ReturnType<typeof workspaceCatalog>, pins: readonly string[]) {
  const byId = new Map<string, typeof catalog[number]>(catalog.map(item => [item.id, item]));
  const pinned = pins.flatMap(id => byId.get(id) ?? []);
  const selected = new Set(pins);
  return { pinned, others: catalog.filter(item => !selected.has(item.id)) };
}

// Keep manual choices stable. The current destination remains accessible even
// when it has no saved accounts. Extra rows follow catalog order, never recency.
export function railPlatforms(
  catalog: ReturnType<typeof partitionWorkspaceCatalog>,
  current: PlatformId | undefined,
  populated: ReadonlySet<PlatformId>,
  disabled: readonly PlatformId[],
) {
  const result = [...catalog.pinned];
  for (const item of catalog.others) {
    if (!item.entry.hidden && !disabled.includes(item.id) && populated.has(item.id)) {
      result.push(item);
    } else if (item.id === current) {
      // Only temporary destinations need a slot. Selecting an existing row must not move it.
      result.splice(catalog.pinned.length, 0, item);
    }
  }
  return result;
}

export function setWorkspacePins(pins: readonly string[], ids: readonly PlatformId[], selected: boolean) {
  if (selected) return [...new Set([...pins, ...ids])];
  const removed = new Set<string>(ids);
  return pins.filter(pin => !removed.has(pin));
}

export function toggleWorkspacePin(pins: readonly string[], id: PlatformId) {
  return setWorkspacePins(pins, [id], !pins.includes(id));
}

export function moveWorkspacePin(pins: readonly string[], id: WorkspaceDestinationId, adjacentId: WorkspaceDestinationId) {
  const copy = [...pins];
  const from = copy.indexOf(id);
  const to = copy.indexOf(adjacentId);
  if (from !== -1 && to !== -1) [copy[from], copy[to]] = [copy[to], copy[from]];
  return copy;
}

export function workspaceQuery(query: string) {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return (terms: readonly (string | undefined)[]) => {
    if (words.length === 0) return true;
    const searchable = terms.filter(Boolean).join(' ').toLowerCase();
    return words.every(word => searchable.includes(word));
  };
}
