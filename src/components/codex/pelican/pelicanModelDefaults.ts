import type { CodexWakeupModelPreset } from '../../../types/codexWakeup';

export function sortedPelicanModels(presets: readonly CodexWakeupModelPreset[]) {
  const version = (id: string) => /^gpt-(\d+)(?:\.(\d+))?/i.exec(id);
  return [...presets].sort((a, b) => {
    const left = version(a.model);
    const right = version(b.model);
    if (!left || !right) return Number(!!right) - Number(!!left);
    return Number(right[1]) - Number(left[1]) || Number(right[2] ?? 0) - Number(left[2] ?? 0);
  });
}
