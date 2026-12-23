/** Token 紧凑显示，与 CC Switch formatTokensShort 一致：中日文用万/亿，其他语言用 K/M/B。 */

function normalizeLanguageTag(language: string): string {
  return language.toLowerCase().replace(/_/g, "-");
}

function isTraditionalChineseLanguage(normalizedLanguage: string): boolean {
  return (
    normalizedLanguage === "zh-tw" ||
    normalizedLanguage.startsWith("zh-hant") ||
    normalizedLanguage.startsWith("zh-hk") ||
    normalizedLanguage.startsWith("zh-mo")
  );
}

/** 万/亿 单位按界面语言选字：简体 万/亿，繁体 萬/億，日文 万/億；其他语言返回 null，改用 K/M/B。 */
export function resolveMyriadUnits(
  language: string,
): { tenThousand: string; hundredMillion: string } | null {
  const normalizedLang = normalizeLanguageTag(language);
  if (isTraditionalChineseLanguage(normalizedLang)) return { tenThousand: "萬", hundredMillion: "億" };
  if (normalizedLang.startsWith("zh")) return { tenThousand: "万", hundredMillion: "亿" };
  if (normalizedLang.startsWith("ja")) return { tenThousand: "万", hundredMillion: "億" };
  return null;
}

export function formatSessionUsageCount(value: number): string {
  return Math.max(0, value || 0).toLocaleString();
}

export function formatSessionUsageTokensShort(
  value: number,
  lang: string,
  compactDecimals: 1 | 2 = 1,
): string {
  if (!Number.isFinite(value) || value <= 0) return "0";
  const decimals = compactDecimals;
  const units = resolveMyriadUnits(lang);
  if (units) {
    if (value >= 1e8) return `${(value / 1e8).toFixed(2)} ${units.hundredMillion}`;
    if (value >= 1e4) return `${(value / 1e4).toFixed(decimals)} ${units.tenThousand}`;
    return value.toLocaleString(units.tenThousand === "萬" ? "zh-TW" : undefined);
  }
  if (value >= 1e9) return `${(value / 1e9).toFixed(2)}B`;
  if (value >= 1e6) return `${(value / 1e6).toFixed(2)}M`;
  if (value >= 1e3) return `${(value / 1e3).toFixed(decimals)}K`;
  return value.toLocaleString();
}

export function formatSessionUsageCostUsd(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value) || value <= 0) {
    return "$0.0000";
  }
  return `$${value.toFixed(4)}`;
}

export const SESSION_USAGE_SUMMARY_PENDING = "—";

export type SessionUsageSummaryLoadState =
  | "scanning"
  | "updating"
  | "ready"
  | "failed";

export type SessionUsageSummaryStatus = "scanning" | "updating" | null;

export function hasTrustedSessionUsageCache(
  report?: { lastSyncedAt?: number | null } | null,
): boolean {
  return (
    typeof report?.lastSyncedAt === "number" &&
    Number.isFinite(report.lastSyncedAt) &&
    report.lastSyncedAt > 0
  );
}

export function resolveSessionUsageSummaryStatus(
  loadState: SessionUsageSummaryLoadState,
  hasTrustedCache: boolean,
): SessionUsageSummaryStatus {
  if (loadState === "scanning" && !hasTrustedCache) return "scanning";
  if (loadState === "updating" && hasTrustedCache) return "updating";
  return null;
}
