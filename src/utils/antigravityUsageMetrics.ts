import type { ExactTokenTotals } from '../types/antigravityTokenUsage';

export function formatAntigravityCacheHitRate(exact: ExactTokenTotals | undefined, lang: string): string {
  if (!exact) return '—';
  const promptTokens = exact.inputTokens + exact.cacheReadTokens + exact.cacheWriteTokens;
  if (promptTokens === 0) return '—';
  return new Intl.NumberFormat(lang, {
    style: 'percent',
    maximumFractionDigits: 1,
  }).format(exact.cacheReadTokens / promptTokens);
}
