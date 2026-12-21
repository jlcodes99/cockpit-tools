export const APIKEY_FUN_REGISTER_URL = 'https://apikey.fan/register?aff=cockpit';
export const APIKEY_FUN_DOCS_URL = 'https://apikey.fan/docs';
export let APIKEY_FUN_GLOBAL_ENDPOINT = 'https://ai.api.tm';
export let APIKEY_FUN_DIRECT_ENDPOINT = 'https://slb.api.tm';
export const APIKEY_FUN_SOURCE_TAG = 'apikey_fun';
export interface RelayRoutes { revision: number; global: string[]; mainland: string[] }
let routes: RelayRoutes = {
  revision: 1,
  global: [APIKEY_FUN_GLOBAL_ENDPOINT, 'https://api.apikey.fan', 'https://api.apikey.fun'],
  mainland: [APIKEY_FUN_DIRECT_ENDPOINT, 'https://slb.apikey.fan', 'https://slb.apikey.fun'],
};

// Only called with the verified state returned by the native client.
export function applyRelayRoutes(next: RelayRoutes) {
  if (next.revision <= routes.revision) return false;
  routes = next;
  APIKEY_FUN_GLOBAL_ENDPOINT = next.global[0];
  APIKEY_FUN_DIRECT_ENDPOINT = next.mainland[0];
  APIKEY_FUN_PROVIDER_BASE_URL = buildApiKeyFunProviderBaseUrl(next.global[0]);
  return true;
}
export const APIKEY_FUN_DEFAULT_MODEL_CATALOG = [
  'gpt-6.1-sol',
  'gpt-5.6-sol',
  'claude-sonnet-4-5',
  'claude-sonnet-4-5-thinking',
  'claude-opus-4-6-thinking',
  'gemini-3-pro-preview',
  'gemini-3-flash-preview',
  'gemini-3.5-flash',
] as const;
export let APIKEY_FUN_PROVIDER_BASE_URL = buildApiKeyFunProviderBaseUrl(
  APIKEY_FUN_GLOBAL_ENDPOINT,
);

export function buildApiKeyFunProviderBaseUrl(endpoint: string): string {
  return `${endpoint.trim().replace(/\/+$/, '')}/v1`;
}

export function normalizeApiKeyFunOfficialUrl(value?: string | null): string {
  const raw = value?.trim() ?? '';
  if (!raw) return '';
  try {
    const parsed = new URL(raw);
    const hostname = parsed.hostname.toLowerCase();
    if (
      parsed.protocol === 'https:' &&
      (hostname === 'apikey.fan' || hostname === 'apikey.fun') &&
      (parsed.pathname === '/' || parsed.pathname === '/register')
    ) {
      return APIKEY_FUN_REGISTER_URL;
    }
  } catch {
    return raw;
  }
  return raw;
}

export function relayRoute(value?: string | null): 'global' | 'mainland' | undefined {
  try {
    const url = new URL(value?.trim() ?? '');
    if (url.username || url.password || url.search || url.hash || !['/', '/v1', '/v1/'].includes(url.pathname)) return;
    if (routes.global.includes(url.origin)) return 'global';
    if (routes.mainland.includes(url.origin)) return 'mainland';
  } catch { return; }
}

export function isApiKeyFunProviderBaseUrl(value?: string | null): boolean {
  const raw = value?.trim() ?? '';
  return Boolean(relayRoute(raw) && /\/v1\/?$/.test(raw));
}

export function normalizeApiKeyFunProviderBaseUrl(value?: string | null): string {
  const raw = value?.trim() ?? '';
  const route = relayRoute(raw);
  return route ? routes[route][0] + (isApiKeyFunProviderBaseUrl(raw) ? '/v1' : '') : raw;
}

export function resolveApiKeyFunWireApi(
  baseUrl?: string | null,
  wireApi?: 'responses' | 'chat_completions' | 'anthropic' | null,
): 'responses' | 'chat_completions' | 'anthropic' | null {
  return isApiKeyFunProviderBaseUrl(baseUrl) ? 'responses' : wireApi ?? null;
}
