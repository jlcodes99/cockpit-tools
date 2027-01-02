import { ALL_PLATFORM_IDS, isPlatformAvailable, type PlatformId } from '../types/platform';

const TRAE_FAMILY_PLATFORM_IDS: PlatformId[] = ['trae', 'trae_solo', 'trae_cn', 'trae_solo_cn'];

const PLATFORM_SETTING_SECTION_IDS: PlatformId[] = ['antigravity', 'codex', 'claude_manager', 'github-copilot', 'windsurf', 'kiro', 'codebuddy', 'codebuddy_cn', 'codebuddy_cli', 'qoder', 'qoder_cn', 'zcode', 't3code', 'orca', 'trae', 'workbuddy', 'workbuddy_ai', 'minimaxcode', 'gemini_desktop', 'zed', 'cursor', 'grok'];

// The selector always says Trae, even when only a different family member is enabled.
export function showPlatformSettingsHeading(id: PlatformId, disabled: readonly PlatformId[]) {
  if (!TRAE_FAMILY_PLATFORM_IDS.includes(id)) return false;
  return id !== 'trae' || TRAE_FAMILY_PLATFORM_IDS.some(
    other => other !== id && isPlatformAvailable(other) && !disabled.includes(other),
  );
}

// Trae has one settings section for the entire family, even if only a variant is enabled.
export function platformSettingSections(disabled: readonly PlatformId[]) {
  const traeVisible = TRAE_FAMILY_PLATFORM_IDS.some(id => !disabled.includes(id));
  return PLATFORM_SETTING_SECTION_IDS.filter(id =>
    isPlatformAvailable(id) && (!disabled.includes(id) || (id === 'trae' && traeVisible)));
}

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
