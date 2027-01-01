import type { CodexProviderWireApi } from '../../../types/codex';
import type { CodexModelProvider, CodexModelProviderApiKey } from '../../../services/codexModelProviderService';
import { resolveCodexModelProviderForApiKey } from '../../../utils/codexModelProviderKeyConfig';

export type ProtocolFilter = 'all' | CodexProviderWireApi;

export function providerModels(provider: CodexModelProvider, key: CodexModelProviderApiKey | null) {
  return resolveCodexModelProviderForApiKey(provider, key?.apiKey).modelCatalog ?? [];
}

export function protocolIndex(providers: CodexModelProvider[], resolve: (provider: CodexModelProvider) => CodexProviderWireApi) {
  const index: Record<CodexProviderWireApi, CodexModelProvider[]> = {
    responses: [], chat_completions: [], anthropic: [],
  };
  for (const provider of providers) index[resolve(provider)].push(provider);
  return index;
}
