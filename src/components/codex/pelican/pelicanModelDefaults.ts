import type { CodexPelicanTestMode } from '../../../types/codexPelican';
import type { CodexWakeupModelPreset } from '../../../types/codexWakeup';
import { readDurableUiSetting, saveDurableUiSetting } from '../../../utils/durableUiSettings';

export type ModelChoice = { model: string; effort: string };
type Preferences = { last?: ModelChoice; pinned?: ModelChoice };

export const pelicanPreferenceKey = (mode: CodexPelicanTestMode) => mode === 'fingerprint'
  ? 'agtools.codex.pelican.fingerprint_model.v1' : 'agtools.codex.pelican.benchmark_model.v1';

export function parsePelicanModels(raw: string | null): Preferences {
  const choice = (value: unknown): ModelChoice | undefined => {
    const entry = value as Partial<ModelChoice> | null;
    if (typeof entry?.model === 'string' && entry.model.trim() && typeof entry.effort === 'string') {
      return { model: entry.model.trim(), effort: entry.effort };
    }
  };
  try {
    const values = JSON.parse(raw || '{}');
    return { last: choice(values?.last), pinned: choice(values?.pinned) };
  } catch { return {}; }
}

export function readPelicanModel(mode: CodexPelicanTestMode): ModelChoice | undefined {
  const saved = parsePelicanModels(readDurableUiSetting(pelicanPreferenceKey(mode)));
  return saved.pinned ?? saved.last;
}

export function savePelicanModel(mode: CodexPelicanTestMode, field: keyof Preferences, choice?: ModelChoice) {
  const key = pelicanPreferenceKey(mode);
  const preferences = parsePelicanModels(readDurableUiSetting(key));
  preferences[field] = choice;
  return saveDurableUiSetting(key, JSON.stringify(preferences), true);
}

export function sortedPelicanModels(presets: readonly CodexWakeupModelPreset[]) {
  const version = (id: string) => /^gpt-(\d+)(?:\.(\d+))?/i.exec(id);
  return [...presets].sort((a, b) => {
    const left = version(a.model);
    const right = version(b.model);
    if (!left || !right) return Number(!!right) - Number(!!left);
    return Number(right[1]) - Number(left[1]) || Number(right[2] ?? 0) - Number(left[2] ?? 0);
  });
}
