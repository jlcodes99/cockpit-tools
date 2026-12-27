import type { TFunction } from 'i18next';
import type { PlatformId } from '../../../types/platform';
import { getPlatformLabel, renderPlatformIcon } from '../../../utils/platformMeta';
import { Boxes, Database, Info, Network, Palette, SlidersHorizontal } from 'lucide-react';

export const settingsSections = [
  ['general', SlidersHorizontal],
  ['appearance', Palette],
  ['platforms', Boxes],
  ['network', Network],
  ['data', Database],
  ['about', Info],
] as const;

export function platformSettingTargets(t: TFunction, platforms: readonly PlatformId[], open: (id: PlatformId) => void) {
  return platforms.map(id => ({
    id: 'platform.' + id, label: getPlatformLabel(id, t), icon: renderPlatformIcon(id, 16),
    group: t('settings.tabs.platforms'), terms: [id, t('nav.settings')], open: () => open(id),
  }));
}
