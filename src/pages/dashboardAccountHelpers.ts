import type { PlatformId } from '../types/platform';
import { getTraeUsage, type TraeAccount } from '../types/trae';
import { getZedUsage, type ZedAccount } from '../types/zed';
import type { ModelProviderUsageSummary } from '../services/modelProviderUsageService';
import type { TraePlatformId } from '../services/traeService';
import { isCodexApiKeyAccount, isCodexChatCompletionsApiKeyAccount, isCodexNewApiAccount, type CodexAccount } from '../types/codex';
import { canShowCodexProviderBalance, isDeepSeekAccount, isMoonshotBalanceUrl } from '../utils/codexDeepSeekAccess';
import { currentCustomProviderUsageState, customProviderUsageBinding } from '../utils/codexCustomProviderUsage';
import { resolveAccountUsageBaseUrl } from '../utils/openaiOfficialUsage';
import { findCodexModelProviderForAccount, type CodexModelProvider } from '../services/codexModelProviderService';
import type { CodexApiKeyUsageState } from '../services/codexApiKeyUsageRefreshService';

export function normalizeDashboardCardPlatformId(platformId: PlatformId): PlatformId {
  return platformId === 'antigravity_ide' ? 'antigravity' : platformId;
}

export function isTraeSuitePlatform(platformId: PlatformId): boolean {
  return (
    platformId === 'trae' ||
    platformId === 'trae_solo' ||
    platformId === 'trae_cn' ||
    platformId === 'trae_solo_cn'
  );
}

export const TRAE_SUITE_DASHBOARD_PLATFORM_IDS: TraePlatformId[] = [
  'trae',
  'trae_solo',
  'trae_cn',
  'trae_solo_cn',
];

export function buildEmptyTraeCurrentIdsByPlatform(): Record<TraePlatformId, string | null> {
  return {
    trae: null,
    trae_solo: null,
    trae_cn: null,
    trae_solo_cn: null,
  };
}

export function pickRecommendedTraeAccount(
  accounts: TraeAccount[],
  currentId?: string | null,
): TraeAccount | null {
  if (accounts.length <= 1) return null;
  const others = accounts.filter((account) => account.id !== currentId);
  if (others.length === 0) return null;

  const getScore = (account: TraeAccount) => {
    const usage = getTraeUsage(account);
    const usedPercent = usage.usedPercent ?? 101;
    return {
      remaining: 100 - usedPercent,
      freshness: account.last_used || account.created_at || 0,
    };
  };

  return others.reduce((best, candidate) => {
    const bestScore = getScore(best);
    const candidateScore = getScore(candidate);
    if (candidateScore.remaining !== bestScore.remaining) {
      return candidateScore.remaining > bestScore.remaining ? candidate : best;
    }
    return candidateScore.freshness > bestScore.freshness ? candidate : best;
  });
}

export function toFiniteNumber(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

export function resolveDashboardCodexBalance(
  account: CodexAccount,
  relayBalanceDisabled: boolean,
  providers: CodexModelProvider[] | undefined,
  cached?: CodexApiKeyUsageState,
) {
  if (!isCodexApiKeyAccount(account)) return { visible: true };
  if (isCodexNewApiAccount(account)) return { visible: !relayBalanceDisabled };

  const chat = isCodexChatCompletionsApiKeyAccount(account);
  const provider = chat && providers ? findCodexModelProviderForAccount(providers, account) : undefined;
  const usage = provider === undefined ? cached : currentCustomProviderUsageState(provider, cached);
  const baseUrl = resolveAccountUsageBaseUrl(account, provider?.baseUrl);
  const custom = provider === undefined ? usage?.summary?.mode === 'custom' : Boolean(provider?.customUsage);
  const visible = canShowCodexProviderBalance(relayBalanceDisabled, baseUrl, usage?.summary?.mode)
    && (!chat || isDeepSeekAccount(account) || isMoonshotBalanceUrl(baseUrl) || custom);
  return { visible, usage, sourceBinding: customProviderUsageBinding(provider) ?? usage?.sourceBinding };
}

export function resolveDashboardCodexApiUsageMode(
  summary?: ModelProviderUsageSummary | null,
): 'new_api' | 'sub2api' | 'deepseek' | null {
  if (!summary) return null;
  if (
    summary.mode === 'new_api' ||
    summary.mode === 'sub2api' ||
    summary.mode === 'deepseek'
  ) {
    return summary.mode;
  }
  if (
    typeof summary.todayRequests === 'number' ||
    typeof summary.todayTotalTokens === 'number'
  ) {
    return 'sub2api';
  }
  const detailKeys = new Set((summary.details ?? []).map((item) => item.key));
  if (
    detailKeys.has('todayRequests') ||
    detailKeys.has('todayTokens') ||
    detailKeys.has('remaining')
  ) {
    return 'sub2api';
  }
  if (
    detailKeys.has('totalGranted') ||
    detailKeys.has('totalAvailable') ||
    detailKeys.has('expiresAt')
  ) {
    return 'new_api';
  }
  return null;
}

export function resolveDashboardCurrentAccount<T extends { id: string }>(
  accounts: T[],
  currentId: string | null | undefined,
  currentAccount?: T | null,
): T | null {
  const normalizedCurrentId = currentId?.trim();
  if (normalizedCurrentId) {
    const matched = accounts.find((account) => account.id === normalizedCurrentId);
    if (matched) return matched;
    if (currentAccount?.id === normalizedCurrentId) return currentAccount;
  }
  return accounts[0] ?? null;
}

export function getZedRecommendationScore(account: ZedAccount): {
  remainingPercent: number;
  freshness: number;
} {
  const usage = getZedUsage(account);
  const remainingValues: number[] = [];

  if (
    usage.remainingCompletions != null &&
    usage.totalCompletions != null &&
    usage.totalCompletions > 0
  ) {
    remainingValues.push((usage.remainingCompletions / usage.totalCompletions) * 100);
  }

  if (
    usage.remainingChat != null &&
    usage.totalChat != null &&
    usage.totalChat > 0
  ) {
    remainingValues.push((usage.remainingChat / usage.totalChat) * 100);
  }

  return {
    remainingPercent:
      remainingValues.length > 0
        ? remainingValues.reduce((sum, value) => sum + value, 0) / remainingValues.length
        : -1,
    freshness: account.last_used || account.created_at || 0,
  };
}
