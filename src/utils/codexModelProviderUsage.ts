import type { CodexApiKeyUsageState } from '../services/codexApiKeyUsageRefreshService';
import {
  findCodexModelProviderForAccount, type CodexModelProvider, type CodexModelProviderApiKey,
} from '../services/codexModelProviderService';
import { isCodexApiKeyAccount, type CodexAccount } from '../types/codex';
import { codexRemoteBindingValue } from './codexRemoteBinding';
import { customProviderUsageBinding } from './codexCustomProviderUsage';
import { resolveOpenAIUsageConfig } from './openaiOfficialUsage';

export function providerUsageKey(provider: CodexModelProvider, key: Pick<CodexModelProviderApiKey, 'apiKey'>): string {
  return provider.id + ':' + codexRemoteBindingValue(provider.baseUrl, key.apiKey);
}

/** Compare readings only for the selected credential, even when two providers share a URL. */
export function selectedProviderUsage(
  providers: CodexModelProvider[],
  selectedKey: (provider: CodexModelProvider) => CodexModelProviderApiKey | null,
  providerCache: Record<string, CodexApiKeyUsageState>,
  accounts: CodexAccount[],
  accountUsage: Record<string, CodexApiKeyUsageState>,
): Record<string, CodexApiKeyUsageState> {
  const byKey = new Map<string, CodexApiKeyUsageState>();
  for (const account of accounts) {
    const key = account.openai_api_key?.trim();
    const usage = accountUsage[account.id];
    if (!key || !usage || !isCodexApiKeyAccount(account)) continue;
    const provider = findCodexModelProviderForAccount(providers, account);
    if (!provider) continue;
    const binding = resolveOpenAIUsageConfig(provider, key)?.binding ?? customProviderUsageBinding(provider);
    if (usage.sourceBinding !== binding) continue;
    const id = providerUsageKey(provider, { apiKey: key });
    const existing = byKey.get(id);
    if (!existing || (usage.updatedAt ?? 0) > (existing.updatedAt ?? 0)) byKey.set(id, usage);
  }
  const result: Record<string, CodexApiKeyUsageState> = {};
  for (const provider of providers) {
    const key = selectedKey(provider);
    if (!key) continue;
    // A legacy provider-wide snapshot cannot be attributed when there are multiple keys.
    const id = providerUsageKey(provider, key);
    const saved = providerCache[id]
      ?? (provider.apiKeys.length === 1 ? providerCache[provider.id] : undefined);
    const current = byKey.get(id);
    const binding = resolveOpenAIUsageConfig(provider, key.apiKey)?.binding ?? customProviderUsageBinding(provider);
    const manual = saved?.sourceBinding === binding ? saved : undefined;
    const usage = manual && (manual.loading || !current || (manual.updatedAt ?? 0) > (current.updatedAt ?? 0))
      ? manual : current;
    if (usage) result[provider.id] = usage;
  }
  return result;
}
