import type { CodexApiKeyUsageState } from '../services/codexApiKeyUsageRefreshService';
import {
  findCodexModelProviderForAccount, type CodexModelProvider, type CodexModelProviderApiKey,
} from '../services/codexModelProviderService';
import { isCodexApiKeyAccount, type CodexAccount } from '../types/codex';
import { codexRemoteBindingValue } from './codexRemoteBinding';
import { customProviderUsageBinding } from './codexCustomProviderUsage';
import { resolveOpenAIUsageConfig } from './openaiOfficialUsage';

export function providerUsageKey(provider: CodexModelProvider, key: CodexModelProviderApiKey): string {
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
  const byKey = new Map<string, CodexAccount>();
  for (const account of accounts) {
    const key = account.openai_api_key?.trim();
    if (key && isCodexApiKeyAccount(account) && accountUsage[account.id]) byKey.set(key, account);
  }
  const result: Record<string, CodexApiKeyUsageState> = {};
  for (const provider of providers) {
    const key = selectedKey(provider);
    if (!key) continue;
    // A legacy provider-wide snapshot cannot be attributed when there are multiple keys.
    const saved = providerCache[providerUsageKey(provider, key)]
      ?? (provider.apiKeys.length === 1 ? providerCache[provider.id] : undefined);
    const account = byKey.get(key.apiKey.trim());
    const linked = account && findCodexModelProviderForAccount(providers, account)?.id === provider.id
      ? accountUsage[account.id] : undefined;
    const binding = resolveOpenAIUsageConfig(provider, key.apiKey)?.binding ?? customProviderUsageBinding(provider);
    const manual = saved?.sourceBinding === binding ? saved : undefined;
    const current = linked?.sourceBinding === binding ? linked : undefined;
    const usage = manual && (manual.loading || !current || (manual.updatedAt ?? 0) > (current.updatedAt ?? 0))
      ? manual : current;
    if (usage) result[provider.id] = usage;
  }
  return result;
}
