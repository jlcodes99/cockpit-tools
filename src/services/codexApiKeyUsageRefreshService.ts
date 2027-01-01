import { resolveOpenAIUsageConfig, resolveAccountUsageBaseUrl, isOpenAIOfficialUsageAccount } from '../utils/openaiOfficialUsage';
import { isCodexChatCompletionsApiKeyAccount, isCodexNewApiAccount, type CodexAccount } from '../types/codex';
import { refreshAccountBatch } from '../utils/accountRefreshBatch';
import {
  isCodexApiKeyUsageQueryEligible,
  isApiKeyFunUsageAccount,
  isDeepSeekAccount,
  isKimiCodeUrl, isMoonshotBalanceUrl,
} from '../utils/codexDeepSeekAccess';
import {
  findCodexModelProviderForAccount,
  listCodexModelProviders,
  queryCodexModelProviderUsage,
  saveImportedCodexUsageTypes,
  syncImportedCodexModelProviders,
  type CodexModelProviderUsageSummary,
} from './codexModelProviderService';
import { isModelProviderUsageUnavailableError, isRelayBalanceDisabledError } from './modelProviderUsageService';
import { customProviderUsageBinding, customProviderUsageForRequest } from '../utils/codexCustomProviderUsage';

export const CODEX_API_KEY_USAGE_CACHE_KEY = 'agtools.codex.apiKeyUsage.cache.v1';
export const CODEX_API_KEY_USAGE_REFRESHED_EVENT = 'codex-api-key-usage-refreshed';

export type CodexApiKeyUsageState = {
  loading: boolean;
  sourceBinding?: string;
  summary?: CodexModelProviderUsageSummary;
  error?: string;
  unavailable?: boolean;
  updatedAt?: number;
};

export function readCodexApiKeyUsageCache(): Record<string, CodexApiKeyUsageState> {
  try {
    const raw = localStorage.getItem(CODEX_API_KEY_USAGE_CACHE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== 'object') return {};

    const next: Record<string, CodexApiKeyUsageState> = {};
    for (const [accountId, value] of Object.entries(parsed)) {
      if (!value || typeof value !== 'object') continue;
      const item = value as Omit<CodexApiKeyUsageState, 'loading'>;
      next[accountId] = {
        loading: false,
        summary: item.summary,
        sourceBinding: item.sourceBinding,
        error: typeof item.error === 'string' ? item.error : undefined,
        unavailable: item.unavailable === true,
        updatedAt:
          typeof item.updatedAt === 'number' && Number.isFinite(item.updatedAt)
            ? item.updatedAt
            : undefined,
      };
    }
    return next;
  } catch {
    return {};
  }
}

export function writeCodexApiKeyUsageCache(
  value: Record<string, CodexApiKeyUsageState>,
): void {
  try {
    localStorage.setItem(
      CODEX_API_KEY_USAGE_CACHE_KEY,
      JSON.stringify(
        Object.fromEntries(
          Object.entries(value).map(([accountId, item]) => [
            accountId,
            {
              summary: item.summary,
              sourceBinding: item.sourceBinding,
              error: item.error,
              unavailable: item.unavailable === true,
              updatedAt: item.updatedAt,
            },
          ]),
        ),
      ),
    );
  } catch {
    // Ignore cache persistence failures; quota refresh remains available.
  }
}

function notifyCodexApiKeyUsageRefreshed(): void {
  window.dispatchEvent(new CustomEvent(CODEX_API_KEY_USAGE_REFRESHED_EVENT));
}

// The account list can arrive while the import is still fetching balances.
// Let that same request populate both the account and provider views.
const importedUsagePending = new Map<string, CodexAccount>();

export function isImportedCodexUsagePending(account: CodexAccount): boolean {
  const pending = importedUsagePending.get(account.id);
  return !!pending && pending.api_base_url === account.api_base_url &&
    pending.api_provider_id === account.api_provider_id && pending.openai_api_key === account.openai_api_key;
}

export async function syncImportedCodexApiKeys(accounts: CodexAccount[]): Promise<void> {
  const saved = await syncImportedCodexModelProviders(accounts);
  const keys = saved.filter(account => !isCodexNewApiAccount(account) && !isImportedCodexUsagePending(account));
  if (!keys.length) return;
  for (const account of keys) importedUsagePending.set(account.id, account);
  void refreshCodexApiKeyUsageForAccounts(keys, { force: true, fromImport: true })
    .catch(() => console.warn('[Codex] Could not refresh imported provider usage'))
    .finally(() => {
      for (const account of keys) {
        if (importedUsagePending.get(account.id) === account) importedUsagePending.delete(account.id);
      }
    });
}

// Arrival order is not request order. A dashboard retry can finish before
// an earlier import or batch publishes its results for the same account.
const latestBalanceQuery = new Map<string, symbol>();

export async function refreshCodexApiKeyUsageForAccounts(
  accounts: CodexAccount[],
  options?: { force?: boolean; fromImport?: boolean },
): Promise<Record<string, CodexApiKeyUsageState>> {
  const batch = Symbol();
  try {
    return await refreshBalanceBatch(accounts, options, batch);
  } finally {
    for (const { id } of accounts) {
      if (latestBalanceQuery.get(id) === batch) latestBalanceQuery.delete(id);
    }
  }
}

async function refreshBalanceBatch(
  accounts: CodexAccount[],
  options: { force?: boolean; fromImport?: boolean } | undefined,
  batch: symbol,
): Promise<Record<string, CodexApiKeyUsageState>> {
  const initialCache = readCodexApiKeyUsageCache();
  const candidates = accounts.filter((account) => {
    const summary = initialCache[account.id]?.summary;
    const mayHaveProviderUsage = isCodexChatCompletionsApiKeyAccount(account)
      || isCodexApiKeyUsageQueryEligible(account, null, summary)
      || Boolean(summary?.cockpit);
    return Boolean(account.openai_api_key?.trim()) && mayHaveProviderUsage;
  });
  if (candidates.length === 0) return {};

  const providers = await listCodexModelProviders();
  const updates: Record<string, CodexApiKeyUsageState> = {};
  const queryAccount = async (account: CodexAccount) => {
    if (options?.fromImport && importedUsagePending.get(account.id) !== account) return;
    const provider = findCodexModelProviderForAccount(providers, account);
    const cachedSummary = initialCache[account.id]?.summary;
    // Newly imported Chat keys have no detected usage protocol yet. Use the
    // provider's normal discovery request once, just like its Refresh action.
    const detectUsage = options?.fromImport && isCodexChatCompletionsApiKeyAccount(account) && provider;
    if (!detectUsage && !isCodexApiKeyUsageQueryEligible(account, provider?.customUsage ? 'custom' : provider?.integrationType, cachedSummary) && !cachedSummary?.cockpit) return;
    const baseUrl = resolveAccountUsageBaseUrl(account, provider?.baseUrl);
    if (!baseUrl) return;
    const apiKey = account.openai_api_key!.trim();
    const usageConfig = resolveOpenAIUsageConfig(provider, apiKey);
    const sourceBinding = usageConfig?.binding ?? customProviderUsageBinding(provider);
    if (isOpenAIOfficialUsageAccount(account, provider?.baseUrl) && !usageConfig) return;
    const cached = initialCache[account.id];
    if (cached?.unavailable && cached.sourceBinding === sourceBinding && !options?.force &&
        !isDeepSeekAccount(account) && !isOpenAIOfficialUsageAccount(account) && !isApiKeyFunUsageAccount(account) &&
        !isKimiCodeUrl(baseUrl) && !isMoonshotBalanceUrl(baseUrl)) return;

    latestBalanceQuery.set(account.id, batch);
    try {
      const summary = await queryCodexModelProviderUsage({
        baseUrl,
        apiKey,
        accountId: account.id,
        usageApiKey: usageConfig?.apiKey,
        integrationType: provider?.integrationType ?? null,
        customUsage: customProviderUsageForRequest(provider),
      });
      updates[account.id] = { loading: false, sourceBinding, summary, updatedAt: Date.now() };
    } catch (error) {
      if (isRelayBalanceDisabledError(error)) return;
      const unavailable = isModelProviderUsageUnavailableError(error);
      updates[account.id] = {
        loading: false,
        sourceBinding,
        summary: initialCache[account.id]?.sourceBinding === sourceBinding ? initialCache[account.id]?.summary : undefined,
        error: unavailable ? undefined : String(error).replace(/^Error:\s*/, ''),
        unavailable,
        updatedAt: Date.now(),
      };
    }
  };

  if (options?.fromImport) {
    const result = await refreshAccountBatch(candidates, queryAccount);
    if (result.failed) console.warn('[Codex] Could not prepare imported balance queries', result.failed);
  } else {
    for (const account of candidates) await queryAccount(account);
  }

  if (Object.keys(updates).length === 0) return {};

  const latestProviders = await listCodexModelProviders();
  // Other card requests can publish while provider metadata is loading.
  const latestCache = readCodexApiKeyUsageCache();
  const published: Record<string, CodexApiKeyUsageState> = {};
  const byId = new Map(candidates.map(account => [account.id, account]));
  const detected = new Map<string, { baseUrl: string; apiKey: string; mode: 'new_api' | 'sub2api' }>();
  for (const [accountId, update] of Object.entries(updates)) {
    if (latestBalanceQuery.get(accountId) !== batch) continue;
    const account = byId.get(accountId);
    if (!account || (options?.fromImport && importedUsagePending.get(accountId) !== account)) continue;
    const latest = latestCache[accountId];
    if ((latest?.updatedAt ?? 0) > (update.updatedAt ?? 0)) continue;
    if (update.sourceBinding || options?.fromImport) {
      const provider = findCodexModelProviderForAccount(latestProviders, account);
      const apiKey = account.openai_api_key!.trim();
      const activeBinding = resolveOpenAIUsageConfig(provider, apiKey)?.binding ??
        customProviderUsageBinding(provider);
      if (activeBinding !== update.sourceBinding) continue;
      if (options?.fromImport) {
        const original = findCodexModelProviderForAccount(providers, account);
        if (original?.id !== provider?.id || original?.baseUrl !== provider?.baseUrl ||
            (provider && !provider.apiKeys.some(key => key.apiKey === apiKey))) continue;
        const mode = update.summary?.mode;
        if (provider && !provider.integrationType && !provider.customUsage && !update.error &&
            !update.unavailable && (mode === 'new_api' || mode === 'sub2api')) {
          detected.set(provider.id, { baseUrl: provider.baseUrl, apiKey, mode });
        }
      }
    }
    latestCache[accountId] = {
      ...update,
      summary: (update.error || update.unavailable) && latest?.sourceBinding === update.sourceBinding
        ? latest?.summary ?? update.summary
        : update.summary,
    };
    published[accountId] = latestCache[accountId];
  }
  if (Object.keys(published).length) {
    writeCodexApiKeyUsageCache(latestCache);
    notifyCodexApiKeyUsageRefreshed();
  }
  if (detected.size) await saveImportedCodexUsageTypes(detected);
  return published;
}
