import { getCodexServiceAccountDisplay, getCodexServiceSourceId } from "../utils/chatgptPlanOverview";
import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import {
  canonicalSummaryWindowKey,
  getAntigravityModelDisplayName,
  isRetiredArgonSummaryGroup,
  isRetiredArgonSummaryWindow,
  resolveSummaryWindowPeriod,
} from "../utils/antigravityModels";
import { resolveEffectiveAntigravityQuota } from "../utils/antigravityQuotaReset";
import type { Account } from "../types/account";
import type {
  CodebuddyAccount,
  CodebuddyOfficialQuotaResource,
} from "../types/codebuddy";
import type { CodexAccount } from "../types/codex";
import type { ClaudeAccount } from "../types/claude";
import type { GitHubCopilotAccount } from "../types/githubCopilot";
import type { WindsurfAccount } from "../types/windsurf";
import type { CursorAccount } from "../types/cursor";
import type { GrokAccount } from "../types/grok";
import type { KiroAccount, KiroAccountStatus } from "../types/kiro";
import type { QoderAccount, QoderSubscriptionInfo } from "../types/qoder";
import type { TraeAccount } from "../types/trae";
import type {
  WorkbuddyAccount,
  WorkbuddyOfficialQuotaResource,
} from "../types/workbuddy";
import type { MinimaxCodeAccount } from "../types/minimaxCode";
import {
  getMinimaxCodeAccountDisplayEmail,
  getMinimaxCodePlanBadge,
} from "../types/minimaxCode";
import { getMiniMaxCodeQuotaGroups } from "../utils/minimaxCode/parser";
import type { ZedAccount } from "../types/zed";
import type { ZcodeAccount } from "../types/zcode";
import type { T3CodeAccount } from "../types/t3code";
import {
  formatResetTimeDisplay,
  getAntigravityTierBadge,
  getQuotaClass as getAntigravityQuotaClass,
  getSubscriptionTier,
  matchModelName,
} from "../utils/account";
import {
  CB_PACKAGE_CODE,
  getCodebuddyAccountDisplayEmail,
  getCodebuddyOfficialQuotaModel,
  getCodebuddyPlanBadge,
  getCodebuddyUsage,
} from "../types/codebuddy";
import {
  formatCodexResetTime,
  formatCodexResetTimeAbsolute,
  getCodexAdditionalQuotaWindows,
  getCodexCodeReviewQuotaMetric,
  getCodexQuotaWindowLabel,
  getCodexEffectiveQuotaPercentages,
  getCodexMonthlyCreditUsage,
  getCodexPlanBadgePresentation,
  getCodexQuotaClass,
  getCodexQuotaWindows,
  isCodexApiKeyAccount,
  isCodexChatgptPlanAccount,
  isCodexChatCompletionsApiKeyAccount,
  isCodexNewApiAccount,
  isCodexPendingOAuthAccount,
} from "../types/codex";
import { withCodexPlanBadgeStyle } from "../utils/codexPreferences";
import { placeCodexMonthlyCreditsLast } from "../utils/codexQuotaItemOrder";
import {
  formatClaudeResetTime,
  getClaudeAccountDisplayEmail,
  getClaudePlanBadge,
  getClaudePlanBadgeClass,
} from "../types/claude";
import {
  resolveClaudeDisplayPercentage,
  resolveClaudeDisplayQuotaClass,
} from "../utils/claudeQuotaDisplayPreference";
import {
  formatGitHubCopilotResetTime,
  getGitHubCopilotPlanBadge,
  getGitHubCopilotPlanBadgeClass,
  getGitHubCopilotPlanBadgeLabel,
  getGitHubCopilotQuotaClass,
  getGitHubCopilotUsage,
} from "../types/githubCopilot";
import {
  formatWindsurfResetTime,
  getWindsurfAccountDisplayEmail,
  getWindsurfOfficialUsageMode,
  getWindsurfMeteredUsage,
  getWindsurfPlanBadgeClass,
  getWindsurfCreditsSummary,
  getWindsurfPlanDisplayName,
  getWindsurfQuotaUsageSummary,
  getWindsurfResolvedPlanLabel,
  getWindsurfQuotaClass,
} from "../types/windsurf";
import {
  formatCursorUsageDollars,
  getCursorAccountDisplayEmail,
  getCursorOnDemandSummary,
  getCursorPlanDisplayName,
  getCursorPlanBadgeClass,
  getCursorUsage,
  isCursorAccountBanned,
} from "../types/cursor";
import {
  formatGrokQuotaUsedTotal,
  getGrokAccountDisplayEmail,
  getGrokPlanBadge,
  getGrokQuotaClass,
  getGrokQuotaSummaryItems,
} from "../types/grok";
import {
  formatKiroResetTime,
  getKiroAccountDisplayEmail,
  getKiroAccountDisplayUserId,
  getKiroAccountLoginProvider,
  getKiroAccountStatus,
  getKiroAccountStatusReason,
  getKiroCreditsSummary,
  getKiroPlanBadgeClass,
  getKiroPlanDisplayName,
  getKiroQuotaClass,
} from "../types/kiro";
import {
  getQoderAccountDisplayEmail,
  getQoderPlanBadge,
  getQoderSubscriptionInfo,
  shouldShowQoderSubscriptionReset,
} from "../types/qoder";
import {
  getTraeAccountDisplayName,
  getTraePlanBadge,
  getTraePlanBadgeClass,
  getTraeUsage,
} from "../types/trae";
import {
  WORKBUDDY_PACKAGE_CODE,
  getWorkbuddyAccountDisplayEmail,
  getWorkbuddyOfficialQuotaModel,
  getWorkbuddyPlanBadge,
  getWorkbuddyUsage,
} from "../types/workbuddy";
import {
  getZedAccountDisplayEmail,
  getZedEditPredictionsMetrics,
  getZedEditPredictionsLabel,
  getZedPlanBadge,
  getZedUsage,
} from "../types/zed";
import {
  getZcodeAccountDisplayEmail,
  getZcodePlanBadge,
  getZcodeQuotaGroups,
  getZcodeUsage,
} from "../types/zcode";
import {
  getT3codeAccountDisplayEmail,
  getT3codePlanBadge,
  getT3codeQuotaGroups,
  getT3codeUsage,
  hasT3codeResolvedIdentity,
} from "../types/t3code";
import type { DisplayGroup } from "../services/groupService";
import type { OfficialQuotaModel } from "../types/codebuddy-suite";
import { getQuotaCategoryGroups } from "../utils/codebuddy-suite";
import { getWorkbuddyAiCredits, getWorkbuddyAiPlan, getWorkbuddyCredits, workbuddyCreditPercent } from "../utils/workbuddyCredits";

type Translate = {
  (key: string): string;
  (key: string, defaultValue: string): string;
  (key: string, options: Record<string, unknown>): string;
  (key: string, defaultValue: string, options: Record<string, unknown>): string;
};

export interface UnifiedQuotaMetric {
  key: string;
  label: string;
  percentage: number;
  quotaClass: string;
  valueText: string;
  resetText?: string;
  progressPercent?: number;
  showProgress?: boolean;
  resetAt?: string | number | null;
  used?: number;
  total?: number;
  left?: number;
  hintText?: string;
  windowStatsText?: string;
  windowStats?: import('../utils/codexWindowStats').CodexWindowStats;
}

export interface UnifiedAccountPresentation {
  id: string;
  displayName: string;
  planLabel: string;
  planTitle?: string;
  planClass: string;
  quotaItems: UnifiedQuotaMetric[];
  cycleText?: string;
  sublineText?: string;
  sublineClass?: string;
}

export interface KiroAccountPresentation extends UnifiedAccountPresentation {
  userIdText: string;
  signedInWithText: string;
  addOnExpiryText: string;
  accountStatus: KiroAccountStatus;
  accountStatusReason: string | null;
  isBanned: boolean;
  hasStatusError: boolean;
}

export interface QuotaPreviewLine {
  key: string;
  label: string;
  percentage: number;
  quotaClass: string;
  text: string;
  title: string;
}

export type AgQuotaDisplayItem = {
  key: string;
  label: string;
  percentage: number;
  resetTime: string;
  stale?: boolean;
  blockedByWeekly?: boolean;
  summaryGroup?: { id: string; name: string };
};

export type CreditMetrics = {
  usedPercent: number;
  used: number;
  total: number;
  left: number;
};

function toFiniteNumber(value: number | null | undefined): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function toJsonRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function readNumber(
  value: Record<string, unknown> | null,
  key: string,
): number | null {
  const raw = value?.[key];
  return typeof raw === "number" && Number.isFinite(raw) ? raw : null;
}

function readString(
  value: Record<string, unknown> | null,
  key: string,
): string {
  const raw = value?.[key];
  return typeof raw === "string" ? raw.trim() : "";
}

function readBoolean(
  value: Record<string, unknown> | null,
  key: string,
): boolean {
  return value?.[key] === true;
}

function clampPercent(value: number): number {
  if (!Number.isFinite(value)) return 0;
  if (value <= 0) return 0;
  if (value >= 100) return 100;
  return Math.round(value);
}

function normalizeUnixSeconds(
  value: number | null | undefined,
): number | undefined {
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
    return undefined;
  }
  if (value > 10_000_000_000) {
    return Math.floor(value / 1000);
  }
  return Math.floor(value);
}

function formatQuotaNumber(value: number | null | undefined): string {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return "0";
  }
  return new Intl.NumberFormat("en-US", { maximumFractionDigits: 2 }).format(
    Math.max(0, value),
  );
}

function formatRequestCount(value: number | null | undefined): string {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return "0";
  }
  return new Intl.NumberFormat("en-US", {
    maximumFractionDigits: Number.isInteger(value) ? 0 : 1,
  }).format(Math.max(0, value));
}

function formatUsdCurrency(value: number | null | undefined): string {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return "$0.00";
  }
  return `$${value.toFixed(2)}`;
}

function formatMicrosUsd(value: number | null | undefined): string {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return "$0.00";
  }
  return formatUsdCurrency(value / 1_000_000);
}

function resolveSimplePlanClass(planLabel: string | null | undefined): string {
  const normalized = (planLabel || "").trim().toLowerCase();
  if (!normalized) return "unknown";
  if (normalized.includes("enterprise") || normalized.includes("team"))
    return "enterprise";
  if (normalized.includes("trial")) return "trial";
  if (
    normalized.includes("pro") ||
    normalized.includes("plus") ||
    normalized.includes("ultra") ||
    normalized.includes("ultimate")
  ) {
    return "pro";
  }
  if (normalized.includes("free")) return "free";
  return "unknown";
}

function getRemainingQuotaClass(remainPercent: number | null): string {
  if (remainPercent == null || !Number.isFinite(remainPercent)) return "high";
  if (remainPercent <= 10) return "low";
  if (remainPercent <= 30) return "medium";
  return "high";
}

function formatMetricResetText(
  resetTime: number | null | undefined,
  t: Translate,
): string {
  const normalized = normalizeUnixSeconds(resetTime);
  return normalized ? formatCodexResetTime(normalized, t) : "";
}

function buildUsageStatusSubline(
  isNormal: boolean,
  t: Translate,
  normalKey: string,
  abnormalKey: string,
): Pick<UnifiedAccountPresentation, "sublineText" | "sublineClass"> {
  return {
    sublineText: isNormal ? t(normalKey, "正常") : t(abnormalKey, "异常"),
    sublineClass: isNormal ? "high" : "critical",
  };
}

function resolveCodebuddyResourceLabel(
  resource: CodebuddyOfficialQuotaResource,
  t: Translate,
): string {
  if (resource.packageCode === CB_PACKAGE_CODE.extra) {
    return t("codebuddy.extraCredit.title", "加量包");
  }
  if (resource.packageCode === CB_PACKAGE_CODE.activity) {
    return t("codebuddy.quotaQuery.packageTitle.activity", "活动赠送包");
  }
  if (
    resource.packageCode === CB_PACKAGE_CODE.free ||
    resource.packageCode === CB_PACKAGE_CODE.gift ||
    resource.packageCode === CB_PACKAGE_CODE.freeMon
  ) {
    return t("codebuddy.quotaQuery.packageTitle.base", "基础体验包");
  }
  if (
    resource.packageCode === CB_PACKAGE_CODE.proMon ||
    resource.packageCode === CB_PACKAGE_CODE.proYear
  ) {
    return t("codebuddy.quotaQuery.packageTitle.pro", "专业版订阅");
  }
  return (
    resource.packageName ||
    t("codebuddy.quotaQuery.packageUnknown", "套餐信息未知")
  );
}

function resolveWorkbuddyResourceLabel(
  resource: WorkbuddyOfficialQuotaResource,
  t: Translate,
): string {
  if (resource.packageCode === WORKBUDDY_PACKAGE_CODE.extra) {
    return t("workbuddy.extraCredit.title", "加量包");
  }
  if (resource.packageCode === WORKBUDDY_PACKAGE_CODE.activity) {
    return t("workbuddy.quotaQuery.packageTitle.activity", "活动赠送包");
  }
  if (
    resource.packageCode === WORKBUDDY_PACKAGE_CODE.free ||
    resource.packageCode === WORKBUDDY_PACKAGE_CODE.gift ||
    resource.packageCode === WORKBUDDY_PACKAGE_CODE.freeMon
  ) {
    return t("workbuddy.quotaQuery.packageTitle.base", "基础体验包");
  }
  if (
    resource.packageCode === WORKBUDDY_PACKAGE_CODE.proMon ||
    resource.packageCode === WORKBUDDY_PACKAGE_CODE.proYear
  ) {
    return resource.packageName || "PRO";
  }
  return (
    resource.packageName ||
    t("workbuddy.quotaQuery.packageUnknown", "套餐信息未知")
  );
}

function resolveResourceTimeText(
  resource: Pick<
    CodebuddyOfficialQuotaResource | WorkbuddyOfficialQuotaResource,
    "isBasePackage" | "refreshAt" | "expireAt"
  >,
  t: Translate,
  updatedAtKey: string,
  expireAtKey: string,
): string {
  const primaryTime = resource.isBasePackage
    ? resource.refreshAt
    : resource.expireAt;
  const fallbackTime = resource.isBasePackage
    ? resource.expireAt
    : resource.refreshAt;
  const primaryText = formatMetricResetText(primaryTime, t);
  if (primaryText) {
    return resource.isBasePackage
      ? t(updatedAtKey, {
          time: primaryText,
          defaultValue: "下次刷新时间：{{time}}",
        })
      : t(expireAtKey, {
          time: primaryText,
          defaultValue: "到期时间：{{time}}",
        });
  }
  const fallbackText = formatMetricResetText(fallbackTime, t);
  if (fallbackText) {
    return resource.isBasePackage
      ? t(expireAtKey, {
          time: fallbackText,
          defaultValue: "到期时间：{{time}}",
        })
      : t(updatedAtKey, {
          time: fallbackText,
          defaultValue: "下次刷新时间：{{time}}",
        });
  }
  return "";
}

export function buildCreditMetrics(
  used: number | null | undefined,
  total: number | null | undefined,
  left: number | null | undefined,
): CreditMetrics {
  const safeUsed = toFiniteNumber(used);
  const safeTotal = toFiniteNumber(total);
  const safeLeft = toFiniteNumber(left);

  let usedPercent = 0;
  if (safeTotal != null && safeTotal > 0) {
    if (safeUsed != null) {
      usedPercent = clampPercent((safeUsed / safeTotal) * 100);
    } else if (safeLeft != null) {
      usedPercent = clampPercent(((safeTotal - safeLeft) / safeTotal) * 100);
    }
  }

  return {
    usedPercent,
    used: safeUsed ?? 0,
    total: safeTotal ?? 0,
    left: safeLeft ?? 0,
  };
}


export function getAntigravityGroupResetTimestamp(
  account: Account,
  group: DisplayGroup,
): number | null {
  if (!account.quota?.models?.length) {
    return null;
  }

  let earliest: number | null = null;
  for (const model of account.quota.models) {
    const belongsToGroup = group.models.some((groupModelId) =>
      matchModelName(model.name, groupModelId),
    );
    if (!belongsToGroup) {
      continue;
    }
    const parsed = new Date(model.reset_time);
    if (Number.isNaN(parsed.getTime())) {
      continue;
    }
    const timestamp = parsed.getTime();
    if (earliest === null || timestamp < earliest) {
      earliest = timestamp;
    }
  }
  return earliest;
}
export function isAccountNeedsReauth(
  account: Account,
  verificationStatusMap?: Record<string, string>,
): boolean {
  const reason = account.disabled_reason || (verificationStatusMap ? verificationStatusMap[account.id] : undefined);
  if (reason === 'verification_required' || reason?.startsWith('invalid_grant')) {
    return true;
  }
  const qErr = account.quota_error;
  if (qErr?.reason === 'VALIDATION_REQUIRED') {
    return true;
  }
  if (Boolean(qErr?.validation_url)) {
    return true;
  }
  if (
    qErr?.message &&
    (qErr.message.includes('Verify your account') ||
      qErr.message.includes('VALIDATION_REQUIRED') ||
      qErr.message.includes('invalid_grant'))
  ) {
    return true;
  }
  return false;
}

export function getAntigravityQuotaDisplayItems(
  account: Account,
  _displayGroups: DisplayGroup[],
  { inferLegacyWindows = true } = {},
): AgQuotaDisplayItem[] {
  const effectiveQuota = resolveEffectiveAntigravityQuota(
    account.quota,
    Date.now(),
    Boolean(account.disabled),
  );
  const models = effectiveQuota?.models || [];
  const tier = getSubscriptionTier(effectiveQuota);
  const isFree = tier === 'FREE';
  const stale = effectiveQuota?.quota_data_stale || effectiveQuota?.quota_summary_stale || undefined;
  // Model percentages can stand in for legacy records only. A modern summary
  // may omit a window or be unavailable while model data still succeeds.
  const legacyModels = inferLegacyWindows && !stale && effectiveQuota?.quota_summary_updated_at == null
    ? models
    : [];
  const summaryWindows = (effectiveQuota?.quota_summary_groups ?? [])
    .filter(group => !isRetiredArgonSummaryGroup(group.id))
    .flatMap(group => group.windows ?? []);
  function reportedWindow(alias: string, key: string) {
    const model = models.find(({ name }) => name === alias || name === key);
    if (model) return model;
    const window = summaryWindows.find(({ id }) => id === alias || id === key);
    return window && { ...window, name: window.id, reset_time: window.reset_time ?? '' };
  }
  const result: AgQuotaDisplayItem[] = [];
  const isSharedGemini = (rawName: string) => {
    const name = rawName.toLowerCase();
    return name.includes('gemini') && !name.includes('argon') && !name.includes('carbon');
  };

  let claude5h: (typeof models)[0] | undefined;
  let claudeWeekly: (typeof models)[0] | undefined;
  let gemini5h: (typeof models)[0] | undefined;
  let geminiWeekly: (typeof models)[0] | undefined;
  const carbonWeekly = reportedWindow('gemini-carbon-wtu-weekly', 'carbon:weekly');

  if (isFree) {
    // 免费账号仅有 Weekly 额度，不显示 5h 额度
    claudeWeekly =
      reportedWindow('3p-weekly', 'claude:weekly') ||
      legacyModels.find((m) => m.name.toLowerCase().includes('claude'));

    geminiWeekly =
      reportedWindow('gemini-weekly', 'gemini:weekly') ||
      legacyModels.find((m) => isSharedGemini(m.name));
  } else {
    // Claude 5h
    claude5h = reportedWindow('3p-5h', 'claude:5h');
    if (!claude5h) {
      claude5h = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return name.includes('claude') && (name.includes('high') || !name.includes('low'));
      });
    }
    if (!claude5h) {
      claude5h = legacyModels.find((m) => m.name.toLowerCase().includes('claude'));
    }

    // Claude Weekly
    claudeWeekly = reportedWindow('3p-weekly', 'claude:weekly');
    if (!claudeWeekly) {
      claudeWeekly = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return name.includes('claude') && name.includes('low');
      });
    }

    // Gemini 5h
    gemini5h = reportedWindow('gemini-5h', 'gemini:5h');
    if (!gemini5h) {
      gemini5h = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return isSharedGemini(name) && name.includes('pro') && name.includes('high');
      });
    }
    if (!gemini5h) {
      gemini5h = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return isSharedGemini(name) && name.includes('high');
      });
    }
    if (!gemini5h) {
      gemini5h = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return isSharedGemini(name) && name.includes('flash');
      });
    }
    if (!gemini5h) {
      gemini5h = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return isSharedGemini(name) && !name.includes('low');
      });
    }
    if (!gemini5h) {
      gemini5h = legacyModels.find((m) => isSharedGemini(m.name));
    }

    // Gemini Weekly
    geminiWeekly = reportedWindow('gemini-weekly', 'gemini:weekly');
    if (!geminiWeekly) {
      geminiWeekly = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return isSharedGemini(name) && name.includes('pro') && name.includes('low');
      });
    }
    if (!geminiWeekly) {
      geminiWeekly = legacyModels.find((m) => {
        const name = m.name.toLowerCase();
        return isSharedGemini(name) && name.includes('low');
      });
    }
  }

  const claudeWeeklyResetAt = Date.parse(claudeWeekly?.reset_time ?? '');
  const claude5hBlocked = !isFree && !stale && claudeWeekly?.summary_exhausted === true
    && (Number.isNaN(claudeWeeklyResetAt) || claudeWeeklyResetAt > Date.now());
  if (claude5h || claude5hBlocked) {
    result.push({
      key: 'claude:5h',
      label: 'Claude (5h)',
      percentage: claude5h?.percentage ?? 0,
      resetTime: claude5h?.reset_time ?? '',
      stale,
      blockedByWeekly: claude5hBlocked,
    });
  }
  if (claudeWeekly) {
    result.push({
      key: 'claude:weekly',
      label: 'Claude (Weekly)',
      percentage: claudeWeekly.percentage,
      resetTime: claudeWeekly.reset_time,
      stale,
    });
  }
  if (gemini5h) {
    result.push({
      key: 'gemini:5h',
      label: 'Gemini (5h)',
      percentage: gemini5h.percentage,
      resetTime: gemini5h.reset_time,
      stale,
    });
  }
  if (geminiWeekly) {
    result.push({
      key: 'gemini:weekly',
      label: 'Gemini (Weekly)',
      percentage: geminiWeekly.percentage,
      resetTime: geminiWeekly.reset_time,
      stale,
    });
  }
  if (carbonWeekly) {
    result.push({
      key: 'carbon:weekly',
      label: 'Gemini 4 Carbon (Weekly)',
      percentage: carbonWeekly.percentage,
      resetTime: carbonWeekly.reset_time,
      stale,
    });
  }

  const emittedKeys = new Set(result.map((item) => item.key.toLowerCase()));
  for (const group of effectiveQuota?.quota_summary_groups ?? []) {
    if (isRetiredArgonSummaryGroup(group.id)) {
      continue;
    }
    for (const win of group.windows ?? []) {
      const rawId = win.id.trim();
      if (!rawId || isRetiredArgonSummaryWindow(rawId)) {
        continue;
      }
      const period = resolveSummaryWindowPeriod(rawId, win.period);
      const canonicalKey = canonicalSummaryWindowKey(rawId, period);
      const lowerId = rawId.toLowerCase();
      if (
        emittedKeys.has(canonicalKey.toLowerCase())
        || emittedKeys.has(lowerId)
        || ANTIGRAVITY_QUOTA_WINDOW_IDS.has(canonicalKey)
        || ANTIGRAVITY_QUOTA_WINDOW_IDS.has(rawId)
      ) {
        continue;
      }
      if (isFree && period === '5h') {
        continue;
      }
      emittedKeys.add(canonicalKey.toLowerCase());
      emittedKeys.add(lowerId);
      const matchingModel = models.find((m) => m.name.toLowerCase() === lowerId);
      const periodLabel = period === 'weekly' ? 'Weekly' : period;
      result.push({
        key: canonicalKey,
        label: periodLabel ? `${group.name} (${periodLabel})` : group.name,
        summaryGroup: { id: group.id, name: group.name },
        percentage: win.percentage,
        resetTime: win.reset_time || matchingModel?.reset_time || '',
        stale,
      });
    }
  }

  return result;
}

const ANTIGRAVITY_QUOTA_WINDOW_IDS = new Set([
  '3p-5h', '3p-weekly', 'claude:5h', 'claude:weekly',
  'gemini-5h', 'gemini-weekly', 'gemini:5h', 'gemini:weekly',
  'gemini-argon-5h', 'argon:5h', 'argon:weekly',
  'carbon:weekly', 'gemini-carbon-wtu-weekly',
]);

export function getAntigravityModelQuotaDisplayItems(account: Account): AgQuotaDisplayItem[] {
  const effectiveQuota = resolveEffectiveAntigravityQuota(
    account.quota,
    Date.now(),
    Boolean(account.disabled),
  );
  const summaryWindowIds = new Set(
    (effectiveQuota?.quota_summary_groups ?? []).flatMap((group) =>
      (group.windows ?? []).map((win) => win.id),
    ),
  );
  return (effectiveQuota?.models ?? [])
    .filter(({ name }) =>
      !ANTIGRAVITY_QUOTA_WINDOW_IDS.has(name)
      && !summaryWindowIds.has(name)
      && !isRetiredArgonSummaryWindow(name),
    )
    .map((model) => ({
      key: model.name,
      label: model.display_name || getAntigravityModelDisplayName(model.name),
      percentage: model.percentage,
      resetTime: model.reset_time,
      stale: effectiveQuota?.quota_data_stale || undefined,
    }));
}

export function buildAntigravityAccountPresentation(
  account: Account,
  displayGroups: DisplayGroup[],
  t: Translate,
): UnifiedAccountPresentation {
  const tierBadge = getAntigravityTierBadge(account.quota);
  const quotaItems = getAntigravityQuotaDisplayItems(
    account,
    displayGroups,
  ).map((item) => {
    if (item.blockedByWeekly) {
      const reason = t('common.shared.quota.weeklyLimitReached');
      return {
        key: item.key,
        label: item.label,
        percentage: 0,
        quotaClass: 'neutral',
        valueText: '—',
        hintText: reason,
        resetText: reason,
        showProgress: false,
      };
    }
    return {
      key: item.key,
      label: item.label,
      percentage: item.percentage,
      quotaClass: getAntigravityQuotaClass(item.percentage),
      valueText: `${item.percentage}%`,
      hintText: item.stale ? t('common.shared.quota.cachedRefreshFailed') : undefined,
      resetText: [
        item.stale ? t('common.shared.quota.cachedRefreshFailed') : '',
        item.resetTime ? formatResetTimeDisplay(item.resetTime, t) : '',
      ].filter(Boolean).join(' · '),
      resetAt: item.resetTime,
    };
  });

  return {
    id: account.id,
    displayName: account.email,
    planLabel: tierBadge.label,
    planTitle: tierBadge.rawTier || tierBadge.label,
    planClass: tierBadge.className,
    quotaItems,
  };
}

function buildCodexNewApiQuotaItems(
  account: CodexAccount,
  t: Translate,
): UnifiedQuotaMetric[] {
  const raw = toJsonRecord(account.quota?.raw_data);
  const provider = readString(raw, "provider");
  if (provider !== "cockpit-api" && provider !== "new-api") {
    return [];
  }
  const profile = toJsonRecord(raw?.profile);
  const usage = toJsonRecord(raw?.usage) ?? toJsonRecord(profile?.usage);
  const total =
    readNumber(usage, "total_granted") ?? readNumber(raw, "total_granted") ?? 0;
  const used =
    readNumber(usage, "total_used") ?? readNumber(raw, "total_used") ?? 0;
  const available =
    readNumber(usage, "total_available") ??
    readNumber(raw, "total_available") ??
    0;
  const unlimited =
    readBoolean(usage, "unlimited_quota") ||
    readBoolean(raw, "unlimited_quota");
  const percentage =
    unlimited || total <= 0
      ? unlimited
        ? 100
        : 0
      : clampPercent((available / total) * 100);
  const expiresAt = readNumber(usage, "expires_at");
  const valueText = unlimited
    ? t("codex.newApi.quota.unlimited", "不限量")
    : readString(usage, "summary_display") ||
      `${formatQuotaNumber(available)} / ${formatQuotaNumber(total)}`;

  return [
    {
      key: "new_api_quota",
      label: t("codex.newApi.quota.available", "额度"),
      percentage,
      quotaClass: getCodexQuotaClass(percentage),
      valueText,
      resetText: formatMetricResetText(expiresAt, t),
      resetAt: expiresAt,
      used,
      total,
      left: available,
      hintText: t("codex.newApi.quota.usedHint", {
        used: formatQuotaNumber(used),
        defaultValue: "已用 {{used}}",
      }),
    },
  ];
}

function getCodexQuotaWindowTitle(
  windowMinutes: number | undefined,
  fallback: "hourly" | "weekly",
  t: Translate,
): string {
  const label = getCodexQuotaWindowLabel(windowMinutes, fallback);
  if (label === "5h") {
    return t("codex.quota.hourly", "5小时配额");
  }
  if (label === "7d" || label === "Weekly") {
    return t("codex.quota.weekly", "周配额");
  }
  const weeks = /^(\d+)\s*w(?:eek)?s?$/i.exec(label);
  if (weeks) {
    return t("codex.quota.windowWeeks", {
      count: Number(weeks[1]),
      defaultValue: "{{count}} 周配额",
    });
  }
  const days = /^(\d+)d$/.exec(label);
  if (days) {
    return t("codex.quota.windowDays", {
      count: Number(days[1]),
      defaultValue: "{{count}} 天配额",
    });
  }
  const hours = /^(\d+)h$/.exec(label);
  if (hours) {
    return t("codex.quota.windowHours", {
      count: Number(hours[1]),
      defaultValue: "{{count}} 小时配额",
    });
  }
  const minutes = /^(\d+)m$/.exec(label);
  if (minutes) {
    return t("codex.quota.windowMinutes", {
      count: Number(minutes[1]),
      defaultValue: "{{count}} 分钟配额",
    });
  }
  return label;
}

export function buildCodexAccountPresentation(
  account: CodexAccount,
  t: Translate,
): UnifiedAccountPresentation {
  if (isCodexChatgptPlanAccount(account) && getCodexServiceSourceId(account) === account.id) {
    const source = t('chatgptPlan.title');
    const planBadge = getCodexPlanBadgePresentation(account);
    return {
      id: account.id,
      displayName: account.account_name?.trim() || account.email || source,
      planLabel: account.plan_type?.trim() || account.service_source_plan_badge ? planBadge.label : source,
      planClass: withCodexPlanBadgeStyle(planBadge.className),
      // This authorization has no official remaining-quota endpoint.
      quotaItems: [],
    };
  }
  // Verified bindings borrow original account display data only. Endpoint
  // credentials, eligibility and runtime health never consume this copy.
  account = getCodexServiceAccountDisplay(account);
  const displayName = isCodexApiKeyAccount(account)
    ? resolveCodexAccountDisplayName(account, t("common.apiKeyAccount"))
    : account.email;
  const effectiveQuota = getCodexEffectiveQuotaPercentages(account.quota);
  const weeklyBlocksHourlyHint = effectiveQuota.weeklyBlocksHourly
    ? t("codex.quota.weeklyBlocksHourly", "周额度为 0，5小时额度已不可用")
    : "";
  const newApiQuotaItems = isCodexNewApiAccount(account)
    ? buildCodexNewApiQuotaItems(account, t)
    : [];
  const quotaItems: UnifiedQuotaMetric[] =
    isCodexChatCompletionsApiKeyAccount(account)
      ? []
      : newApiQuotaItems.length > 0
      ? newApiQuotaItems
      : getCodexQuotaWindows(account.quota).map((window) => {
          const windowTitle = getCodexQuotaWindowTitle(
            window.windowMinutes,
            window.id === "secondary" ? "weekly" : "hourly",
            t,
          );
          return {
            key: window.id,
            label: window.label,
            percentage: window.percentage,
            quotaClass: getCodexQuotaClass(window.percentage),
            valueText: `${window.percentage}%`,
            resetText: window.resetTime
              ? formatCodexResetTime(window.resetTime, t)
              : "",
            resetAt: window.resetTime,
            hintText: [
              windowTitle,
              window.id === "primary" ? weeklyBlocksHourlyHint : "",
            ]
              .filter(Boolean)
              .join("\n"),
          };
        });
  const monthlyCreditUsage = isCodexChatCompletionsApiKeyAccount(account)
    ? null
    : getCodexMonthlyCreditUsage(account.quota);
  const monthlyCreditAmount =
    monthlyCreditUsage?.remaining ??
    Number.parseFloat(monthlyCreditUsage?.balance ?? "");
  const hasMonthlyCredits =
    monthlyCreditUsage != null &&
    (monthlyCreditUsage.unlimited === true ||
      (typeof monthlyCreditAmount === "number" &&
        Number.isFinite(monthlyCreditAmount) &&
        monthlyCreditAmount > 0));
  if (hasMonthlyCredits) {
    const total = monthlyCreditUsage.total;
    const remaining = monthlyCreditUsage.remaining;
    const percentage = monthlyCreditUsage.unlimited
      ? 100
      : monthlyCreditUsage.remainingPercent != null
        ? monthlyCreditUsage.remainingPercent
        : total != null && total > 0 && remaining != null
          ? clampPercent((remaining / total) * 100)
          : 0;
    const amountText = monthlyCreditUsage.unlimited
      ? t("codex.quota.unlimitedCredits", "∞")
      : remaining != null
        ? formatQuotaNumber(remaining)
        : monthlyCreditUsage.balance
          ? t("codex.quota.creditBalance", {
              balance: monthlyCreditUsage.balance,
              defaultValue: "{{balance}}",
            })
          : t("common.shared.quota.noData", "暂无配额数据");
    quotaItems.push({
      key: "monthly_credits",
      label: t("codex.quota.monthlyCredits", "Credits"),
      percentage,
      quotaClass: "neutral",
      valueText: t("codex.quota.monthlyCreditsInline", {
        value: amountText,
        defaultValue: "Credits：{{value}}",
      }),
      resetText: monthlyCreditUsage.resetTime
        ? formatCodexResetTime(monthlyCreditUsage.resetTime, t)
        : "",
      resetAt: monthlyCreditUsage.resetTime,
      used: monthlyCreditUsage.used,
      total,
      left: remaining,
      hintText: t("codex.quota.monthlyCreditsHint", "本月 credits 剩余"),
      showProgress: false,
    });
  }
  const additionalQuotaItems =
    !isCodexChatCompletionsApiKeyAccount(account)
      ? getCodexAdditionalQuotaWindows(account.quota).map((window) => {
          const windowTitle = getCodexQuotaWindowTitle(
            window.windowMinutes,
            window.windowKind === "secondary" ? "weekly" : "hourly",
            t,
          );
          const limitLabel =
            window.limitLabel || t("codex.quota.additional", "额外额度");
          const hintText = [
            `${limitLabel} · ${windowTitle}`,
            [window.limitName, window.meteredFeature]
              .filter(Boolean)
              .join(" · "),
          ]
            .filter(Boolean)
            .join("\n");
          return {
            key: window.id,
            label: `${limitLabel} ${window.label}`,
            percentage: window.percentage,
            quotaClass: getCodexQuotaClass(window.percentage),
            valueText: `${window.percentage}%`,
            resetText: window.resetTime
              ? formatCodexResetTime(window.resetTime, t)
              : "",
            resetAt: window.resetTime,
            hintText,
          };
        })
      : [];
  quotaItems.push(...additionalQuotaItems);
  const codeReviewMetric = getCodexCodeReviewQuotaMetric(account.quota);
  if (codeReviewMetric) {
    quotaItems.push({
      key: "code_review",
      label: "Code Review",
      percentage: codeReviewMetric.percentage,
      quotaClass: getCodexQuotaClass(codeReviewMetric.percentage),
      valueText: `${codeReviewMetric.percentage}%`,
      resetText: codeReviewMetric.resetTime
        ? formatCodexResetTime(codeReviewMetric.resetTime, t)
        : "",
      resetAt: codeReviewMetric.resetTime,
      hintText: t("codex.quota.codeReview", "Code Review"),
    });
  }
  const planBadge = isCodexPendingOAuthAccount(account)
    ? {
        label: t("codex.pendingAuth.badge", "待授权"),
        className: "pending-auth",
      }
    : getCodexPlanBadgePresentation(account);

  return {
    id: account.id,
    displayName,
    planLabel: planBadge.label,
    planClass: withCodexPlanBadgeStyle(planBadge.className),
    quotaItems: placeCodexMonthlyCreditsLast(quotaItems),
  };
}

export function buildClaudeAccountPresentation(
  account: ClaudeAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const quotaItems: UnifiedQuotaMetric[] = [];
  if (account.quota) {
    const fiveHourDisplay = resolveClaudeDisplayPercentage(
      account.quota.five_hour_percentage,
    );
    const sevenDayDisplay = resolveClaudeDisplayPercentage(
      account.quota.seven_day_percentage,
    );
    quotaItems.push({
      key: "five_hour",
      label: t("claude.quota.fiveHour", "Current session"),
      percentage: fiveHourDisplay,
      quotaClass: resolveClaudeDisplayQuotaClass(
        account.quota.five_hour_percentage,
      ),
      valueText: `${fiveHourDisplay}%`,
      resetText: formatClaudeResetTime(account.quota.five_hour_reset_time),
      resetAt: account.quota.five_hour_reset_time,
    });
    quotaItems.push({
      key: "seven_day",
      label: t("claude.quota.sevenDay", "Current week (all models)"),
      percentage: sevenDayDisplay,
      quotaClass: resolveClaudeDisplayQuotaClass(
        account.quota.seven_day_percentage,
      ),
      valueText: `${sevenDayDisplay}%`,
      resetText: formatClaudeResetTime(account.quota.seven_day_reset_time),
      resetAt: account.quota.seven_day_reset_time,
    });
  }

  return {
    id: account.id,
    displayName: getClaudeAccountDisplayEmail(account),
    planLabel: getClaudePlanBadge(account) || t("claude.desktopOAuth.planUnknown", "订阅未知"),
    planClass: getClaudePlanBadgeClass(account),
    quotaItems,
    sublineText: account.quota_error?.message,
    sublineClass: account.quota_error ? "critical" : undefined,
  };
}

function buildCopilotMetric(
  percentage: number | null | undefined,
  included: boolean | undefined,
  quotaClassGetter: (value: number) => string,
  includedText: string,
  usageText?: string,
) {
  if (included) {
    return {
      valueText: includedText,
      percentage: 100,
      quotaClass: quotaClassGetter(0),
    };
  }
  if (typeof percentage !== "number" || !Number.isFinite(percentage)) {
    return {
      valueText: "-",
      percentage: 0,
      quotaClass: quotaClassGetter(0),
    };
  }
  const normalized = Math.max(0, Math.min(100, Math.round(percentage)));
  return {
    valueText: usageText || `${normalized}%`,
    percentage: normalized,
    quotaClass: quotaClassGetter(normalized),
  };
}

export function buildGitHubCopilotAccountPresentation(
  account: GitHubCopilotAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const displayName =
    account.email ?? account.github_email ?? account.github_login;
  const planBadge = getGitHubCopilotPlanBadge(account);
  const usage = getGitHubCopilotUsage(account);
  const includedText = t("githubCopilot.usage.included", "Included");
  const premiumUsageText =
    account.copilot_token_based_billing !== true &&
    usage.usedPremiumRequests != null &&
    usage.totalPremiumRequests != null &&
    usage.totalPremiumRequests > 0
      ? t("githubCopilot.usage.usedOfTotal", {
          used: formatRequestCount(usage.usedPremiumRequests),
          total: formatRequestCount(usage.totalPremiumRequests),
          defaultValue: "{{used}} / {{total}}",
        })
      : undefined;

  const inline = buildCopilotMetric(
    usage.inlineSuggestionsUsedPercent,
    usage.inlineIncluded,
    getGitHubCopilotQuotaClass,
    includedText,
  );
  const chat = buildCopilotMetric(
    usage.chatMessagesUsedPercent,
    usage.chatIncluded,
    getGitHubCopilotQuotaClass,
    includedText,
  );
  const premium = buildCopilotMetric(
    usage.premiumRequestsUsedPercent,
    usage.premiumIncluded,
    getGitHubCopilotQuotaClass,
    includedText,
    premiumUsageText,
  );

  const inlineReset =
    account.quota?.hourly_reset_time ?? usage.allowanceResetAt ?? null;
  const chatReset =
    account.quota?.weekly_reset_time ?? usage.allowanceResetAt ?? null;

  return {
    id: account.id,
    displayName,
    planLabel: getGitHubCopilotPlanBadgeLabel(planBadge),
    planClass: getGitHubCopilotPlanBadgeClass(planBadge),
    quotaItems: [
      {
        key: "inline",
        label: t("common.shared.quota.hourly", "Inline Suggestions"),
        percentage: inline.percentage,
        quotaClass: inline.quotaClass,
        valueText: inline.valueText,
        resetText: inlineReset
          ? formatGitHubCopilotResetTime(inlineReset, t)
          : "",
        resetAt: inlineReset,
      },
      {
        key: "chat",
        label: t("common.shared.quota.weekly", "Chat messages"),
        percentage: chat.percentage,
        quotaClass: chat.quotaClass,
        valueText: chat.valueText,
        resetText: chatReset ? formatGitHubCopilotResetTime(chatReset, t) : "",
        resetAt: chatReset,
      },
      {
        key: "premium",
        label: account.copilot_token_based_billing === true
          ? t("common.shared.quota.usage", "Usage")
          : t("githubCopilot.columns.premium", "Premium requests"),
        percentage: premium.percentage,
        quotaClass: premium.quotaClass,
        valueText: premium.valueText,
      },
    ],
  };
}

export function buildWindsurfAccountPresentation(
  account: WindsurfAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const usageMode = getWindsurfOfficialUsageMode(account);
  const credits = getWindsurfCreditsSummary(account);
  const quotaSummary = getWindsurfQuotaUsageSummary(account);
  const rawPlan =
    getWindsurfResolvedPlanLabel(account) ?? credits.planName?.trim() ?? null;
  const normalizedPlan = getWindsurfPlanDisplayName(
    rawPlan ?? account.plan_type ?? null,
  );
  const quotaItems: UnifiedQuotaMetric[] = [];
  const cycleText = credits.planEndsAt
    ? formatWindsurfResetTime(credits.planEndsAt, t)
    : t("common.shared.credits.planEndsUnknown", "配额周期时间未知");

  if (usageMode === "acu") {
    for (const meter of getWindsurfMeteredUsage(account)) {
      const percentage = meter.used != null && meter.limit != null && meter.limit > 0
        ? clampPercent(meter.used / meter.limit * 100) : null;
      const used = meter.used == null ? "--" : formatQuotaNumber(meter.used);
      const limit = meter.limit == null ? "--" : formatQuotaNumber(meter.limit);
      quotaItems.push({ key: meter.key,
        label: t("common.shared.quota.usageWithUnit", { unit: meter.unit }),
        percentage: percentage ?? 0, progressPercent: percentage ?? undefined,
        valueText: `${used} / ${limit}`, quotaClass: getWindsurfQuotaClass(percentage ?? 0),
        showProgress: percentage != null,
      });
    }
  } else if (usageMode === "quota") {
    const dailyUsedPercent =
      quotaSummary.dailyUsedPercent == null
        ? null
        : clampPercent(quotaSummary.dailyUsedPercent);
    const weeklyUsedPercent =
      quotaSummary.weeklyUsedPercent == null
        ? null
        : clampPercent(quotaSummary.weeklyUsedPercent);

    if (!quotaSummary.hideDaily) quotaItems.push({
      key: "daily_quota",
      label: t("windsurf.usageSummary.dailyQuota", "Daily quota usage"),
      percentage: dailyUsedPercent ?? 0,
      progressPercent: dailyUsedPercent ?? 0,
      quotaClass: getWindsurfQuotaClass(dailyUsedPercent ?? 0),
      valueText: dailyUsedPercent == null ? "--" : `${dailyUsedPercent}%`,
      resetText: quotaSummary.dailyResetAt
        ? formatWindsurfResetTime(quotaSummary.dailyResetAt, t)
        : "",
      resetAt: quotaSummary.dailyResetAt,
      showProgress: true,
    });
    if (!quotaSummary.hideWeekly) quotaItems.push({
      key: "weekly_quota",
      label: t("windsurf.usageSummary.weeklyQuota", "Weekly quota usage"),
      percentage: weeklyUsedPercent ?? 0,
      progressPercent: weeklyUsedPercent ?? 0,
      quotaClass: getWindsurfQuotaClass(weeklyUsedPercent ?? 0),
      valueText: weeklyUsedPercent == null ? "--" : `${weeklyUsedPercent}%`,
      resetText: quotaSummary.weeklyResetAt
        ? formatWindsurfResetTime(quotaSummary.weeklyResetAt, t)
        : "",
      resetAt: quotaSummary.weeklyResetAt,
      showProgress: true,
    });
    quotaItems.push({
      key: "extra_usage_balance",
      label: t(
        "windsurf.usageSummary.extraUsageBalance",
        "Extra usage balance",
      ),
      percentage: 0,
      progressPercent: 0,
      quotaClass: "high",
      valueText: formatMicrosUsd(quotaSummary.overageBalanceMicros),
      showProgress: false,
    });
  } else {
    const promptMetrics = buildCreditMetrics(
      credits.promptCreditsUsed,
      credits.promptCreditsTotal,
      credits.promptCreditsLeft,
    );
    const addOnMetrics = buildCreditMetrics(
      credits.addOnCreditsUsed,
      credits.addOnCreditsTotal,
      credits.addOnCredits,
    );
    const totalCreditsLeft = credits.creditsLeft;

    quotaItems.push({
      key: "credits_left",
      label: t("windsurf.credits.title", "Plan"),
      percentage: 0,
      progressPercent: 0,
      quotaClass: "high",
      valueText:
        totalCreditsLeft != null
          ? t("windsurf.credits.left", {
              value: formatQuotaNumber(totalCreditsLeft),
              defaultValue: "{{value}} credits left",
            })
          : t("windsurf.credits.leftUnknown", "Credits left -"),
      showProgress: false,
    });

    quotaItems.push({
      key: "prompt",
      label: t(
        "windsurf.credits.promptCreditsLeftLabel",
        "prompt credits left",
      ),
      percentage: promptMetrics.usedPercent,
      progressPercent: promptMetrics.usedPercent,
      quotaClass: getWindsurfQuotaClass(promptMetrics.usedPercent),
      valueText:
        promptMetrics.total > 0
          ? t("windsurf.credits.promptLeft", {
              remaining: formatQuotaNumber(promptMetrics.left),
              total: formatQuotaNumber(promptMetrics.total),
              defaultValue: "{{remaining}}/{{total}} prompt credits left",
            })
          : promptMetrics.left > 0
            ? t("windsurf.credits.promptLeftNoTotal", {
                remaining: formatQuotaNumber(promptMetrics.left),
                defaultValue: "{{remaining}} prompt credits left",
              })
            : t("windsurf.credits.promptLeftUnknown", "Prompt credits left -"),
      resetText: cycleText,
      used: promptMetrics.used,
      total: promptMetrics.total,
      left: promptMetrics.left,
      showProgress: true,
    });
    quotaItems.push({
      key: "addon",
      label: t(
        "windsurf.credits.addOnCreditsAvailableLabel",
        "add-on credits available",
      ),
      percentage: addOnMetrics.usedPercent,
      progressPercent: addOnMetrics.usedPercent,
      quotaClass: getWindsurfQuotaClass(addOnMetrics.usedPercent),
      valueText: t("windsurf.credits.addOnAvailable", {
        count: formatQuotaNumber(addOnMetrics.left),
        defaultValue: "{{count}} add-on credits available",
      }),
      resetText: cycleText,
      used: addOnMetrics.used,
      total: addOnMetrics.total,
      left: addOnMetrics.left,
      showProgress: true,
    });
  }

  return {
    id: account.id,
    displayName:
      account.email?.trim() || getWindsurfAccountDisplayEmail(account),
    planLabel: rawPlan || normalizedPlan,
    planClass: getWindsurfPlanBadgeClass(rawPlan ?? account.plan_type ?? null),
    cycleText: usageMode === "quota" ? "" : cycleText,
    quotaItems,
  };
}

function buildCodebuddySuiteResourceMetrics(
  model: OfficialQuotaModel,
  t: Translate,
  platform: "codebuddy" | "workbuddy",
): UnifiedQuotaMetric[] {
  const allResources = [...model.resources];
  if (model.extra.total > 0 || model.extra.remain > 0 || model.extra.used > 0) {
    allResources.push(model.extra);
  }
  const resolveLabel = platform === "workbuddy" ? resolveWorkbuddyResourceLabel : resolveCodebuddyResourceLabel;
  return allResources.flatMap((resource, index) => {
    if (resource.total <= 0 && resource.remain <= 0) {
      return [];
    }
    const remainPercent =
      resource.remainPercent ?? Math.max(0, 100 - resource.usedPercent);
    return [{
      key: `resource_${index}`,
      label: resolveLabel(resource, t),
      percentage: clampPercent(resource.usedPercent),
      progressPercent: clampPercent(resource.usedPercent),
      quotaClass: getRemainingQuotaClass(remainPercent),
      valueText: t(`${platform}.quota.usedOfTotal`, {
        used: formatQuotaNumber(resource.used),
        total: formatQuotaNumber(resource.total),
        defaultValue: "{{used}} / {{total}}",
      }),
      resetText: resolveResourceTimeText(
        resource,
        t,
        `${platform}.quotaQuery.updatedAt`,
        `${platform}.quotaQuery.expireAt`,
      ),
      resetAt: resource.refreshAt ?? resource.expireAt,
      used: resource.used,
      total: resource.total,
      left: resource.remain,
      showProgress: true,
    }];
  });
}

function buildCodebuddySuiteCategoryMetrics(
  account: CodebuddyAccount | WorkbuddyAccount,
  t: Translate,
  platform: "codebuddy" | "workbuddy",
): UnifiedQuotaMetric[] {
  return getQuotaCategoryGroups(account, t).filter((group) => group.visible).map((group) => {
    // A single date can label the group only when every resource has that date.
    const [first, ...rest] = group.items;
    const uniformTime = first && rest.every((resource) =>
      resource.isBasePackage === first.isBasePackage && resource.refreshAt === first.refreshAt && resource.expireAt === first.expireAt,
    );
    return {
      key: group.key,
      label: group.label,
      percentage: clampPercent(group.usedPercent),
      progressPercent: clampPercent(group.usedPercent),
      quotaClass: group.quotaClass,
      valueText: group.unlimited ? t("common.shared.quota.unlimited") : t(`${platform}.quota.usedOfTotal`, {
        used: formatQuotaNumber(group.used), total: formatQuotaNumber(group.total),
      }),
      resetText: uniformTime ? resolveResourceTimeText(first, t, `${platform}.quotaQuery.updatedAt`, `${platform}.quotaQuery.expireAt`) : undefined,
      used: group.used,
      total: group.total,
      left: group.remain,
      showProgress: !group.unlimited,
    };
  });
}

function buildWorkbuddyGroupedMetrics(account: WorkbuddyAccount, t: Translate): UnifiedQuotaMetric[] {
  if (!account.enterprise_id) {
    const { groups } = getWorkbuddyCredits(account);
    if (groups.length > 0 && groups.every((group) => group.total > 0)) {
      return groups.map((group) => {
        const usedPercent = clampPercent(group.used / group.total * 100);
        const time = formatMetricResetText(group.time, t);
        return {
          key: group.kind,
          label: t(`workbuddy.credits.${group.kind}`),
          percentage: usedPercent,
          progressPercent: usedPercent,
          quotaClass: getRemainingQuotaClass(group.left / group.total * 100),
          valueText: t("workbuddy.quota.usedOfTotal", {
            used: formatQuotaNumber(group.used), total: formatQuotaNumber(group.total),
          }),
          resetText: time ? t(group.usesExpiry ? "workbuddy.credits.nearestExpiry" : "workbuddy.credits.nextRefresh", { time }) : undefined,
          used: group.used,
          total: group.total,
          left: group.left,
          showProgress: true,
        };
      });
    }
  }
  return buildCodebuddySuiteCategoryMetrics(account, t, "workbuddy");
}

export function buildCodebuddyAccountPresentation(
  account: CodebuddyAccount,
  t: Translate,
  groupQuota = false,
): UnifiedAccountPresentation {
  const planLabel = getCodebuddyPlanBadge(account);
  const usage = getCodebuddyUsage(account);
  const quotaItems = groupQuota
    ? buildCodebuddySuiteCategoryMetrics(account, t, "codebuddy")
    : buildCodebuddySuiteResourceMetrics(getCodebuddyOfficialQuotaModel(account), t, "codebuddy");

  return {
    id: account.id,
    displayName: getCodebuddyAccountDisplayEmail(account),
    planLabel,
    planClass: resolveSimplePlanClass(planLabel),
    quotaItems,
    ...buildUsageStatusSubline(
      usage.isNormal,
      t,
      "codebuddy.usageNormal",
      "codebuddy.usageAbnormal",
    ),
  };
}

export function buildWorkbuddyAccountPresentation(
  account: WorkbuddyAccount,
  t: Translate,
  groupQuota = false,
  international = false,
): UnifiedAccountPresentation {
  const internationalPlan = international ? getWorkbuddyAiPlan(account) : null;
  const planLabel = internationalPlan?.label ?? getWorkbuddyPlanBadge(account);
  const usage = getWorkbuddyUsage(account);
  const credits = international ? getWorkbuddyAiCredits(account) : null;
  const quotaItems: UnifiedQuotaMetric[] = credits?.left != null ? [{
    key: "credits",
    label: t("workbuddy.credits.total"),
    percentage: 0,
    quotaClass: "high",
    valueText: formatQuotaNumber(credits.left),
    left: credits.left,
    showProgress: false,
  }, ...credits.groups.map((group) => {
    const left = workbuddyCreditPercent(group.total, group.left, Math.floor);
    const used = workbuddyCreditPercent(group.total, group.used, Math.round);
    return {
      key: group.kind,
      label: t(`workbuddy.credits.${group.kind}`),
      percentage: used,
      progressPercent: used,
      quotaClass: getRemainingQuotaClass(left),
      valueText: t("workbuddy.credits.remainingPercent", { percent: left }),
      resetAt: group.time,
      total: group.total,
      used: group.used,
      left: group.left,
      showProgress: true,
    };
  })] : groupQuota
    ? buildWorkbuddyGroupedMetrics(account, t)
    : buildCodebuddySuiteResourceMetrics(getWorkbuddyOfficialQuotaModel(account), t, "workbuddy");

  return {
    id: account.id,
    displayName: getWorkbuddyAccountDisplayEmail(account),
    planLabel,
    planClass: internationalPlan?.style ?? resolveSimplePlanClass(planLabel),
    quotaItems,
    ...buildUsageStatusSubline(
      usage.isNormal,
      t,
      "workbuddy.usageNormal",
      "workbuddy.usageAbnormal",
    ),
  };
}

export function buildMiniMaxCodeAccountPresentation(
  account: MinimaxCodeAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const planLabel = getMinimaxCodePlanBadge(account);
  const groups = getMiniMaxCodeQuotaGroups(account, t);
  const resources = groups.flatMap((group) => group.items);
  const quotaItems: UnifiedQuotaMetric[] = resources.map((resource, index) => ({
    key: `resource_${index}`,
    label:
      resource.packageName ??
      t("minimaxCode.extraCredit.title", "Credit Package"),
    percentage: resource.usedPercent,
    progressPercent: resource.usedPercent,
    quotaClass: "high",
    valueText: t("minimaxCode.quota.usedOfTotal", "{{used}} / {{total}}", {
      used: resource.used,
      total: resource.total,
    }),
    resetText: resolveResourceTimeText(
      resource,
      t,
      "minimaxCode.quotaQuery.updatedAt",
      "minimaxCode.quotaQuery.expireAt",
    ),
    resetAt: resource.expireAt ?? resource.refreshAt ?? null,
    used: resource.used,
    total: resource.total,
    left: resource.remain,
    showProgress: true,
  }));
  return {
    id: account.id,
    displayName: getMinimaxCodeAccountDisplayEmail(account),
    planLabel,
    planClass: resolveSimplePlanClass(planLabel),
    quotaItems,
  };
}

export function buildZcodeAccountPresentation(
  account: ZcodeAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const planLabel = getZcodePlanBadge(account);
  const usage = getZcodeUsage(account);
  const quotaItems: UnifiedQuotaMetric[] = [];

  getZcodeQuotaGroups(account, t).forEach((group) => {
    group.items.forEach((resource, index) => {
      if (resource.total <= 0 && resource.remain <= 0 && resource.used <= 0) {
        return;
      }
      const remainPercent =
        resource.remainPercent ??
        (resource.total > 0 ? (resource.remain / resource.total) * 100 : null);
      quotaItems.push({
        key: `${group.key}_${resource.packageCode || index}`,
        label: resource.packageName || group.label,
        percentage: clampPercent(resource.usedPercent),
        progressPercent: clampPercent(resource.usedPercent),
        quotaClass: getRemainingQuotaClass(remainPercent ?? 0),
        valueText: t("zcode.quota.usedOfTotal", {
          used: formatQuotaNumber(resource.used),
          total: formatQuotaNumber(resource.total),
          defaultValue: "{{used}} / {{total}}",
        }),
        resetText: resolveResourceTimeText(
          resource,
          t,
          "zcode.quota.updatedAt",
          "zcode.quota.expireAt",
        ),
        resetAt: resource.refreshAt ?? resource.expireAt,
        used: resource.used,
        total: resource.total,
        left: resource.remain,
        showProgress: true,
      });
    });
  });

  return {
    id: account.id,
    displayName: getZcodeAccountDisplayEmail(account),
    planLabel,
    planClass: resolveSimplePlanClass(planLabel),
    quotaItems,
    ...buildUsageStatusSubline(
      usage.isNormal,
      t,
      "zcode.usageNormal",
      "zcode.usageAbnormal",
    ),
  };
}

export function buildT3codeAccountPresentation(
  account: T3CodeAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const planLabel = getT3codePlanBadge(account, t("t3code.planUnlinked"));
  const usage = getT3codeUsage(account);
  const quotaItems: UnifiedQuotaMetric[] = [];

  getT3codeQuotaGroups(account, t).forEach((group) => {
    group.items.forEach((resource, index) => {
      const remainPercent =
        resource.remainPercent ??
        (resource.total > 0 ? (resource.remain / resource.total) * 100 : null);
      quotaItems.push({
        key: `${group.key}_${resource.packageCode || index}`,
        label: resource.packageName || group.label,
        percentage: clampPercent(resource.usedPercent),
        progressPercent: clampPercent(resource.usedPercent),
        quotaClass: getRemainingQuotaClass(remainPercent ?? 0),
        valueText: t("t3code.quota.usedOfTotal", {
          used: formatQuotaNumber(resource.used),
          total: formatQuotaNumber(resource.total),
          defaultValue: "{{used}} / {{total}}",
        }),
        resetText: resolveResourceTimeText(
          resource,
          t,
          "t3code.quota.updatedAt",
          "t3code.quota.expireAt",
        ),
        resetAt: resource.refreshAt ?? resource.expireAt,
        used: resource.used,
        total: resource.total,
        left: resource.remain,
        showProgress: true,
      });
    });
  });

  return {
    id: account.id,
    displayName: hasT3codeResolvedIdentity(account)
      ? getT3codeAccountDisplayEmail(account)
      : t("t3code.pendingSyncIdentity"),
    planLabel,
    planClass: resolveSimplePlanClass(planLabel),
    quotaItems,
    ...buildUsageStatusSubline(
      usage.isNormal,
      t,
      "t3code.usageNormal",
      quotaItems.length || account.quota_query_last_error ? "t3code.usageAbnormal" : "t3code.usagePending",
    ),
  };
}

export function buildQoderAccountPresentation(
  account: QoderAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const subscription: QoderSubscriptionInfo = getQoderSubscriptionInfo(account);
  const planLabel = getQoderPlanBadge(account);
  const userRemainingPercent =
    subscription.totalUsagePercentage != null
      ? clampPercent(100 - subscription.totalUsagePercentage)
      : subscription.userQuota.remaining != null &&
          subscription.userQuota.total != null &&
          subscription.userQuota.total > 0
        ? clampPercent(
            (subscription.userQuota.remaining / subscription.userQuota.total) *
              100,
          )
        : null;
  const userUsedPercent =
    userRemainingPercent == null
      ? null
      : clampPercent(100 - userRemainingPercent);
  const quotaItems: UnifiedQuotaMetric[] = [];

  if (
    subscription.userQuota.total != null ||
    subscription.userQuota.used != null ||
    subscription.userQuota.remaining != null ||
    userRemainingPercent != null
  ) {
    quotaItems.push({
      key: "included",
      label: t("qoder.usageOverview.includedCredits", "套餐内 Credits"),
      percentage: userRemainingPercent ?? 0,
      progressPercent: userRemainingPercent ?? 0,
      quotaClass: getCursorUsageQuotaClass(userUsedPercent ?? 0),
      valueText:
        userRemainingPercent == null
          ? "--"
          : t("common.shared.quota.leftPercent", { value: userRemainingPercent }),
      resetText:
        subscription.userQuota.used != null ||
        subscription.userQuota.total != null
          ? t("qoder.usageOverview.usedOfTotal", {
              used: formatQuotaNumber(subscription.userQuota.used),
              total: formatQuotaNumber(subscription.userQuota.total),
              defaultValue: "{{used}} / {{total}}",
            })
          : "",
      showProgress: true,
      used: subscription.userQuota.used ?? 0,
      total: subscription.userQuota.total ?? 0,
      left: subscription.userQuota.remaining ?? 0,
    });
  }

  if (
    (subscription.addOnQuota.total ?? 0) > 0 ||
    (subscription.addOnQuota.remaining ?? 0) > 0
  ) {
    const addOnRemainingPercent =
      subscription.addOnQuota.remaining != null &&
      subscription.addOnQuota.total != null &&
      subscription.addOnQuota.total > 0
        ? clampPercent(
            (subscription.addOnQuota.remaining /
              subscription.addOnQuota.total) *
              100,
          )
        : 0;
    quotaItems.push({
      key: "credit_package",
      label: t("common.shared.columns.creditPackage", "Credit Package"),
      percentage: addOnRemainingPercent,
      progressPercent: addOnRemainingPercent,
      quotaClass: getCursorUsageQuotaClass(
        clampPercent(100 - addOnRemainingPercent),
      ),
      valueText: t("qoder.usageOverview.usedOfTotal", {
        used: formatQuotaNumber(subscription.addOnQuota.remaining),
        total: formatQuotaNumber(subscription.addOnQuota.total),
        defaultValue: "{{used}} / {{total}}",
      }),
      showProgress: true,
      used: subscription.addOnQuota.used ?? 0,
      total: subscription.addOnQuota.total ?? 0,
      left: subscription.addOnQuota.remaining ?? 0,
    });
  }

  if (subscription.sharedCreditPackageUsed != null) {
    quotaItems.push({
      key: "shared_credit_package",
      label: t(
        "common.shared.columns.sharedCreditPackage",
        "Shared Credit Package",
      ),
      percentage: 0,
      progressPercent: 0,
      quotaClass: "high",
      valueText: formatQuotaNumber(subscription.sharedCreditPackageUsed),
      showProgress: false,
    });
  }

  return {
    id: account.id,
    displayName: getQoderAccountDisplayEmail(account),
    planLabel,
    planClass: resolveSimplePlanClass(planLabel),
    quotaItems,
    cycleText: shouldShowQoderSubscriptionReset(subscription)
      ? formatMetricResetText(subscription.expiresAt, t)
      : "",
  };
}

export function buildTraeAccountPresentation(
  account: TraeAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const usage = getTraeUsage(account);
  const planLabel = getTraePlanBadge(account);
  const usedPercent =
    typeof usage.usedPercent === "number" && Number.isFinite(usage.usedPercent)
      ? clampPercent(usage.usedPercent)
      : null;
  const remainingPercent =
    usedPercent == null ? null : clampPercent(100 - usedPercent);
  const quotaItems: UnifiedQuotaMetric[] = [];

  if (usage.usageModel === 'credits') {
    quotaItems.push({
      key: "credits", label: t("common.shared.columns.credits"),
      percentage: remainingPercent ?? 0, progressPercent: remainingPercent ?? 0,
      quotaClass: getCursorUsageQuotaClass(usedPercent ?? 0),
      valueText: `${usage.creditsUsed == null ? "--" : formatQuotaNumber(usage.creditsUsed)} / ${usage.creditsUnlimited ? t("common.shared.quota.unlimited") : usage.creditsLimit == null ? "--" : formatQuotaNumber(usage.creditsLimit)}`,
      showProgress: usedPercent != null,
    });
  } else if (
    remainingPercent != null ||
    usage.spentUsd != null ||
    usage.totalUsd != null ||
    usage.resetAt != null
  ) {
    quotaItems.push({
      key: "usage",
      label: t("common.shared.quota.usage"),
      percentage: remainingPercent ?? 0,
      progressPercent: remainingPercent ?? 0,
      quotaClass: getCursorUsageQuotaClass(usedPercent ?? 0),
      valueText:
        remainingPercent == null
          ? "--"
          : t("common.shared.quota.leftPercent", { value: remainingPercent }),
      resetText:
        usage.spentUsd != null && usage.totalUsd != null
          ? t("trae.quota.usedOfTotal", {
              used: formatQuotaNumber(usage.spentUsd),
              total: formatQuotaNumber(usage.totalUsd),
              defaultValue: "${{used}} / ${{total}}",
            })
          : formatMetricResetText(usage.resetAt, t),
      showProgress: true,
    });
  }

  if (usage.payAsYouGoOpen != null) {
    quotaItems.push({
      key: "pay_as_you_go",
      label: t("trae.quota.payAsYouGoLabel", "On-Demand Usage"),
      percentage: 0,
      progressPercent: 0,
      quotaClass: usage.payAsYouGoOpen ? "high" : "medium",
      valueText:
        usage.payAsYouGoUsd != null
          ? formatUsdCurrency(usage.payAsYouGoUsd)
          : usage.payAsYouGoOpen
            ? t("common.enabled", "Enabled")
            : t("common.disabled", "Disabled"),
      showProgress: false,
    });
  }

  return {
    id: account.id,
    displayName: getTraeAccountDisplayName(account),
    planLabel,
    planClass: getTraePlanBadgeClass(planLabel),
    quotaItems,
    cycleText: formatMetricResetText(usage.nextBillingAt ?? usage.resetAt, t),
  };
}

function shouldShowKiroAddOn(
  addOnMetrics: CreditMetrics,
  bonusExpireDays: number | null | undefined,
): boolean {
  return (
    addOnMetrics.left > 0 ||
    addOnMetrics.used > 0 ||
    addOnMetrics.total > 0 ||
    (typeof bonusExpireDays === "number" &&
      Number.isFinite(bonusExpireDays) &&
      bonusExpireDays > 0)
  );
}

export function buildKiroAccountPresentation(
  account: KiroAccount,
  t: Translate,
): KiroAccountPresentation {
  const credits = getKiroCreditsSummary(account);
  const rawPlan =
    account.plan_name?.trim() ||
    account.plan_tier?.trim() ||
    credits.planName?.trim() ||
    "";
  const normalizedPlan = getKiroPlanDisplayName(
    rawPlan || account.plan_type || null,
  );
  const promptMetrics = buildCreditMetrics(
    credits.promptCreditsUsed,
    credits.promptCreditsTotal,
    credits.promptCreditsLeft,
  );
  const addOnMetrics = buildCreditMetrics(
    credits.addOnCreditsUsed,
    credits.addOnCreditsTotal,
    credits.addOnCredits,
  );
  const showAddOn = shouldShowKiroAddOn(addOnMetrics, credits.bonusExpireDays);
  const accountStatus = getKiroAccountStatus(account);
  const accountStatusReason = getKiroAccountStatusReason(account);
  const provider = getKiroAccountLoginProvider(account);
  const signedInWithText = provider
    ? t("kiro.account.signedInWithProvider", {
        provider,
        defaultValue: "Signed in with {{provider}}",
      })
    : t("kiro.account.signedInWithUnknown");

  const addOnExpiryText =
    typeof credits.bonusExpireDays === "number" &&
    Number.isFinite(credits.bonusExpireDays)
      ? t("kiro.credits.expiryDays", {
          days: Math.max(0, Math.round(credits.bonusExpireDays)),
          defaultValue: "{{days}} days",
        })
      : t("kiro.credits.expiryUnknown", "—");
  const cycleText = credits.planEndsAt
    ? formatKiroResetTime(credits.planEndsAt, t)
    : t("common.shared.credits.planEndsUnknown", "配额周期时间未知");

  const quotaItems: UnifiedQuotaMetric[] = [
    {
      key: "prompt",
      label: t("common.shared.columns.promptCredits", "User Prompt credits"),
      percentage: promptMetrics.usedPercent,
      quotaClass: getKiroQuotaClass(promptMetrics.usedPercent),
      valueText: `${promptMetrics.usedPercent}%`,
      resetText: cycleText,
      used: promptMetrics.used,
      total: promptMetrics.total,
      left: promptMetrics.left,
    },
  ];

  if (showAddOn) {
    quotaItems.push({
      key: "addon",
      label: t(
        "common.shared.columns.addOnPromptCredits",
        "Add-on prompt credits",
      ),
      percentage: addOnMetrics.usedPercent,
      quotaClass: getKiroQuotaClass(addOnMetrics.usedPercent),
      valueText: `${addOnMetrics.usedPercent}%`,
      resetText: cycleText,
      used: addOnMetrics.used,
      total: addOnMetrics.total,
      left: addOnMetrics.left,
    });
  }

  return {
    id: account.id,
    displayName: getKiroAccountDisplayEmail(account),
    userIdText: getKiroAccountDisplayUserId(account),
    signedInWithText,
    addOnExpiryText,
    planLabel: rawPlan || normalizedPlan,
    planClass: getKiroPlanBadgeClass(rawPlan || normalizedPlan),
    accountStatus,
    accountStatusReason,
    isBanned: accountStatus === "banned",
    hasStatusError: accountStatus === "error",
    cycleText,
    quotaItems,
  };
}

export interface CursorAccountPresentation extends UnifiedAccountPresentation {
  isBanned: boolean;
}

function normalizeCursorUsagePercent(
  raw: number | null | undefined,
): number | null {
  if (raw == null || !Number.isFinite(raw)) {
    return null;
  }
  const base = raw > 0 && raw < 1 ? 1 : raw;
  return clampPercent(base);
}

function getCursorUsageQuotaClass(usedPercent: number): string {
  if (usedPercent >= 90) return "low";
  if (usedPercent >= 70) return "medium";
  return "high";
}

export function buildCursorAccountPresentation(
  account: CursorAccount,
  t: Translate,
): CursorAccountPresentation {
  const planLabel = getCursorPlanDisplayName(account);
  const usage = getCursorUsage(account);
  const quotaItems: UnifiedQuotaMetric[] = [];
  const quotaLabel = usage.allowancePeriod === "weekly"
    ? t("cursor.quota.weeklyUsage")
    : usage.allowancePeriod === "monthly"
      ? t("cursor.quota.monthlyUsage")
      : t("common.shared.quota.usage");
  const addValue = (key: string, label: string, valueText: string, resetText?: string) => {
    quotaItems.push({ key, label, valueText, resetText, percentage: 0, quotaClass: "neutral", showProgress: false });
  };
  const addPercent = (key: string, label: string, raw: number | null | undefined, resetAt?: number | null) => {
    const percentage = normalizeCursorUsagePercent(raw);
    quotaItems.push({
      key,
      label,
      percentage: percentage ?? 0,
      quotaClass: percentage == null ? "neutral" : getCursorUsageQuotaClass(percentage),
      valueText: percentage == null ? "—" : t("cursor.quota.usedPercent", { percent: Math.round(percentage) }),
      showProgress: percentage != null,
      resetAt,
      resetText: resetAt === undefined ? undefined : t("common.shared.quota.resetAt", {
        time: resetAt ? formatCodexResetTimeAbsolute(resetAt) : "—",
      }),
    });
  };

  if (usage.unifiedBilling) {
    addPercent("total", quotaLabel, usage.totalPercentUsed, usage.allowanceResetAt ?? null);
    const credits = usage.credits;
    addValue("balance", t("cursor.quota.additionalBalance"), formatCursorUsageDollars(credits?.balanceCents));
    addValue("monthly_used", t("cursor.quota.additionalMonthlyUsed"), formatCursorUsageDollars(credits?.monthlyUsedCents));
    addValue("monthly_limit", t("cursor.quota.additionalMonthlyLimit"), credits?.monthlyLimitCents === null
      ? t("cursor.quota.limitUnset")
      : formatCursorUsageDollars(credits?.monthlyLimitCents));
    const enabled = credits?.autoTopUpEnabled;
    const topUpDetails = enabled && credits && (credits.autoTopUpThresholdCents != null || credits.autoTopUpAmountCents != null)
      ? t("cursor.quota.autoTopUpDetails", {
        threshold: formatCursorUsageDollars(credits.autoTopUpThresholdCents),
        amount: formatCursorUsageDollars(credits.autoTopUpAmountCents),
      })
      : undefined;
    addValue("auto_top_up", t("cursor.quota.autoTopUp"), enabled == null ? "—" : t(enabled ? "common.enabled" : "common.disabled"), topUpDetails);
  } else {
    if (usage.inlineSuggestionsUsedPercent != null || usage.allowanceResetAt != null) {
      addPercent("total", quotaLabel, usage.inlineSuggestionsUsedPercent, usage.allowanceResetAt ?? null);
      if (usage.planUsedCents != null && usage.planLimitCents != null && usage.planLimitCents > 0) {
        const amount = `${formatCursorUsageDollars(usage.planUsedCents)} / ${formatCursorUsageDollars(usage.planLimitCents)}`;
        quotaItems[0].resetText = `${amount} · ${quotaItems[0].resetText}`;
      }
    }
    if (usage.autoPercentUsed != null) {
      addPercent("auto", t("cursor.quota.cursorModels"), usage.autoPercentUsed);
    }
    if (usage.apiPercentUsed != null) {
      addPercent("api", t("cursor.quota.otherModels"), usage.apiPercentUsed);
    }
    const onDemand = getCursorOnDemandSummary(usage);
    if (!onDemand.isDisabled && onDemand.limitCents != null && onDemand.hasFixedLimit) {
      const percentage = onDemand.usedCents == null ? null : onDemand.usedCents / onDemand.limitCents * 100;
      addPercent("on_demand", t("cursor.quota.onDemand"), percentage);
      quotaItems[quotaItems.length - 1].resetText =
        `${formatCursorUsageDollars(onDemand.usedCents)} / ${formatCursorUsageDollars(onDemand.limitCents)}`;
    } else if (onDemand.isDisabled || onDemand.isUnlimited || onDemand.usedCents != null || onDemand.limitCents != null) {
      const amount = formatCursorUsageDollars(onDemand.usedCents);
      const limit = onDemand.limitCents == null ? null : formatCursorUsageDollars(onDemand.limitCents);
      if (onDemand.isDisabled || onDemand.isUnlimited) {
        addValue("on_demand", t("cursor.quota.onDemand"), onDemand.isDisabled
          ? t("common.disabled")
          : t("common.shared.quota.unlimited"), onDemand.usedCents != null ? amount : undefined);
      } else {
        addValue("on_demand", t("cursor.quota.onDemand"), limit == null ? amount : `${amount} / ${limit}`);
      }
    }
    if (account.sand_usage) {
      addPercent("sand", t("cursor.quota.sandUsage"), account.sand_usage.percent_used, account.sand_usage.reset_at);
      if (account.sand_usage.stale) {
        quotaItems[quotaItems.length - 1].hintText = t("common.shared.quota.cachedRefreshFailed");
      }
    }
  }
  if (quotaItems.length === 0) {
    addValue("total", quotaLabel, "—");
  }

  return {
    id: account.id,
    displayName: getCursorAccountDisplayEmail(account),
    planLabel,
    planClass: getCursorPlanBadgeClass(account.membership_type?.trim() || account.plan_type, account),
    isBanned: isCursorAccountBanned(account),
    quotaItems,
  };
}


export function buildGrokAccountPresentation(
  account: GrokAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const quotaItems: UnifiedQuotaMetric[] = getGrokQuotaSummaryItems(account, t).map(
    (item) => {
      const usedPercent = clampPercent(item.percentage);
      const remaining = clampPercent(100 - Math.floor(usedPercent));
      const amountText = formatGrokQuotaUsedTotal(item.used, item.total);
      const left =
        item.used != null && item.total != null
          ? Math.max(0, item.total - item.used)
          : null;
      // 与 Gemini 一致：文案与进度条均为剩余%（额度越少条越短）；颜色按已用比例
      const remainingText = t("common.shared.quota.leftPercent", "{{value}}% left", {
        value: Math.round(remaining),
      });
      const valueText = amountText
        ? `${amountText} · ${remainingText}`
        : remainingText;
      return {
        key: item.key,
        label: item.label,
        percentage: remaining,
        progressPercent: remaining,
        quotaClass: getGrokQuotaClass(usedPercent),
        valueText,
        resetAt: item.resetAtMs,
        resetText: formatMetricResetText(item.resetAtMs, t),
        used: item.used ?? usedPercent,
        total: item.total ?? 100,
        left: left ?? remaining,
        showProgress: true,
      };
    },
  );

  const planBadge = getGrokPlanBadge(account);
  return {
    id: account.id,
    displayName: getGrokAccountDisplayEmail(account),
    planLabel: planBadge || t("common.none", "暂无"),
    // Missing tier (暂无) uses Free styling, not red unknown.
    planClass: planBadge ? "plan-badge-default" : "free",
    quotaItems,
  };
}

export function buildZedAccountPresentation(
  account: ZedAccount,
  t: Translate,
): UnifiedAccountPresentation {
  const planLabel = getZedPlanBadge(account);
  const usage = getZedUsage(account);
  const editUsedPercent =
    usage.chatMessagesUsedPercent == null
      ? null
      : clampPercent(usage.chatMessagesUsedPercent);
  const editRemainingPercent =
    editUsedPercent == null ? null : clampPercent(100 - editUsedPercent);
  const hasEditPredictions =
    account.edit_predictions_used != null ||
    Boolean(account.edit_predictions_limit_raw?.trim());
  const editMetrics = hasEditPredictions
    ? getZedEditPredictionsMetrics(account)
    : null;
  const quotaItems: UnifiedQuotaMetric[] = [];

  if (editMetrics) {
    quotaItems.push({
      key: "edit_predictions",
      label: "Edit Predictions",
      percentage: editUsedPercent ?? 0,
      progressPercent: editUsedPercent ?? 0,
      quotaClass: getRemainingQuotaClass(editRemainingPercent),
      valueText: getZedEditPredictionsLabel(account),
      used: editMetrics.used,
      total: editMetrics.total,
      left: editMetrics.left,
      showProgress: true,
    });
  }

  if (account.has_overdue_invoices != null) {
    quotaItems.push({
      key: "overdue_invoices",
      label: t("zed.page.overdueField", "是否欠费"),
      percentage: 0,
      progressPercent: 0,
      quotaClass: account.has_overdue_invoices ? "low" : "high",
      valueText: account.has_overdue_invoices
        ? t("zed.page.overdueYes", "是")
        : t("zed.page.overdueNo", "否"),
      showProgress: false,
    });
  }

  return {
    id: account.id,
    displayName: getZedAccountDisplayEmail(account),
    planLabel,
    planClass: resolveSimplePlanClass(planLabel),
    quotaItems,
    sublineText: account.subscription_status?.trim() || undefined,
  };
}

export function buildQuotaPreviewLines(
  quotaItems: UnifiedQuotaMetric[],
  limit = 3,
): QuotaPreviewLine[] {
  return quotaItems.slice(0, Math.max(0, limit)).map((item) => ({
    key: item.key,
    label: item.label,
    percentage: item.percentage,
    quotaClass: item.quotaClass,
    text: `${item.label} ${item.valueText}`,
    title: item.hintText
      ? `${item.label} ${item.valueText} · ${item.hintText}`
      : `${item.label} ${item.valueText}`,
  }));
}
