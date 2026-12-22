import { ALL_PLATFORM_IDS, type PlatformId } from '../types/platform';

type MenuEntry = { targetPlatformId: PlatformId | null; platformIds: readonly PlatformId[] };

export function platformSettingsOrderForMenu(
  sidebar: readonly MenuEntry[],
  more: readonly MenuEntry[],
): Record<PlatformId, number> {
  const entries = [...sidebar, ...more];
  // Keep each visible shortcut in its actual slot, including independently pinned group members.
  const ids = new Set<PlatformId>();
  const add = (id: PlatformId) => {
    if (id.startsWith('trae_')) ids.add('trae');
    ids.add(id);
  };
  for (const entry of entries) if (entry.targetPlatformId) add(entry.targetPlatformId);
  for (const entry of entries) entry.platformIds.forEach(add);
  // Settings-only platforms remain reachable even without a navigation entry.
  ALL_PLATFORM_IDS.forEach(add);
  return Object.fromEntries([...ids].map((id, index) => [id, index])) as Record<PlatformId, number>;
}
