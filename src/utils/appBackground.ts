import type { CSSProperties } from 'react';

export const BACKGROUND_PRESETS = ['default', 'mist', 'forest', 'dusk', 'sand', 'custom'] as const;
export type BackgroundPreset = typeof BACKGROUND_PRESETS[number];
export type BackgroundPosition = 'center' | 'top' | 'bottom';
export interface AppBackgroundSettings {
  preset: BackgroundPreset;
  strength: number;
  blur: number;
  position: BackgroundPosition;
}
export const DEFAULT_APP_BACKGROUND: AppBackgroundSettings = {
  preset: 'default', strength: 55, blur: 0, position: 'center',
};
// The settings sheet and its previews use the middle stop of each built-in skin.
export const BACKGROUND_TONES = {
  mist: '#9bafe5', forest: '#3d857b', dusk: '#8c88c4', sand: '#d4ac8c',
} as const;
const GRADIENTS: Record<Exclude<BackgroundPreset, 'custom' | 'default'>, string> = {
  mist: `radial-gradient(ellipse at 10% 5%, #86c5dc, transparent 65%), linear-gradient(130deg, #dfeaf5, ${BACKGROUND_TONES.mist} 65%, #d0d9ed)`,
  forest: `radial-gradient(ellipse at 85% 15%, #b4d8ad, transparent 60%), linear-gradient(135deg, #9ecdbf, ${BACKGROUND_TONES.forest} 70%, #284d55)`,
  dusk: `radial-gradient(ellipse at 15% 10%, #edc2da, transparent 60%), linear-gradient(140deg, #bdb4e5, ${BACKGROUND_TONES.dusk} 60%, #4b688b)`,
  sand: `radial-gradient(ellipse at 85% 5%, #fae5b5, transparent 60%), linear-gradient(130deg, #ecdbcb, ${BACKGROUND_TONES.sand} 65%, #a98c87)`,
};
const clamp = (value: unknown, fallback: number, max: number) =>
  typeof value === 'number' && Number.isFinite(value) ? Math.min(max, Math.max(0, value)) : fallback;

export function normalizeAppBackground(value: Partial<AppBackgroundSettings> = {}): AppBackgroundSettings {
  return {
    preset: BACKGROUND_PRESETS.includes(value.preset as BackgroundPreset) ? value.preset! : 'default',
    strength: clamp(value.strength, 55, 100),
    blur: clamp(value.blur, 0, 20),
    position: value.position === 'top' || value.position === 'bottom' ? value.position : 'center',
  };
}

export function appBackgroundStyle(settings: AppBackgroundSettings, imageUrl: string | null): CSSProperties {
  const backgroundImage = settings.preset === 'custom'
    ? imageUrl ? `url("${imageUrl}")` : 'none'
    : settings.preset === 'default' ? 'none' : GRADIENTS[settings.preset];
  return {
    backgroundImage,
    opacity: settings.strength / 100,
    filter: `blur(${settings.blur}px)`,
    backgroundPosition: `center ${settings.position}`,
  };
}
