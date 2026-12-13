import md5 from 'blueimp-md5';
import type { ClaudeAccount } from '../types/claude';
import { queryModelProviderUsage, type ModelProviderUsageSummary } from '../services/modelProviderUsageService';

const CLAUDE_API_KEY_USAGE_CACHE_KEY = 'agtools.claude.apiKeyUsage.cache.v1';
// Old ID and credential entries could both contain another Gateway's balance.
const USAGE_KEY_PREFIX = 'usage:v2:';
const CLAUDE_API_KEY_USAGE_REFRESH_THROTTLE_MS = 10 * 1000;

const inFlight = new Map<string, Promise<ModelProviderUsageSummary>>();
const lastSuccess = new Map<string, number>();

export function requestClaudeApiKeyUsage(account: ClaudeAccount) {
  const key = usageKey(account);
  if (!key) return;
  const pending = inFlight.get(key);
  if (pending) return pending;
  const previous = lastSuccess.get(key);
  const started = Date.now();
  if (previous !== undefined && started - previous < CLAUDE_API_KEY_USAGE_REFRESH_THROTTLE_MS) return;

  const request = queryModelProviderUsage({
    baseUrl: account.api_base_url?.trim() ?? '',
    apiKey: account.api_key?.trim() ?? '',
    integrationType: null,
  }).then((summary) => {
    lastSuccess.set(key, started);
    return summary;
  }).finally(() => inFlight.delete(key));
  inFlight.set(key, request);
  return request;
}

export type ClaudeApiKeyUsageState = {
  loading: boolean;
  summary?: ModelProviderUsageSummary;
  error?: string;
  unavailable?: boolean;
  updatedAt?: number;
};

export function readClaudeApiKeyUsageCache(): Record<string, ClaudeApiKeyUsageState> {
  try {
    const raw = localStorage.getItem(CLAUDE_API_KEY_USAGE_CACHE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== 'object') return {};
    const next: Record<string, ClaudeApiKeyUsageState> = {};
    Object.entries(parsed).forEach(([key, value]) => {
      if (!key.startsWith(USAGE_KEY_PREFIX)) return;
      if (!value || typeof value !== 'object') return;
      const item = value as {
        summary?: ModelProviderUsageSummary;
        error?: string;
        unavailable?: boolean;
        updatedAt?: number;
      };
      next[key] = {
        loading: false,
        summary: item.summary,
        error: typeof item.error === 'string' ? item.error : undefined,
        unavailable: item.unavailable === true,
        updatedAt:
          typeof item.updatedAt === 'number' && Number.isFinite(item.updatedAt)
            ? item.updatedAt
            : undefined,
      };
    });
    return next;
  } catch {
    return {};
  }
}

export function writeClaudeApiKeyUsageCache(value: Record<string, ClaudeApiKeyUsageState>): void {
  try {
    localStorage.setItem(
      CLAUDE_API_KEY_USAGE_CACHE_KEY,
      JSON.stringify(
        Object.fromEntries(
          Object.entries(value).map(([key, item]) => [
            key,
            {
              summary: item.summary,
              error: item.error,
              unavailable: item.unavailable === true,
              updatedAt: item.updatedAt,
            },
          ]),
        ),
      ),
    );
  } catch {
    // ignore storage failures
  }
}

function usageKey(account: ClaudeAccount): string | undefined {
  const apiKey = account.api_key?.trim();
  const raw = account.api_base_url?.trim();
  if (!apiKey || !raw) return;
  let baseUrl = raw;
  try {
    const url = new URL(raw);
    url.hash = '';
    url.pathname = url.pathname.replace(/\/+$/, '');
    baseUrl = url.href;
  } catch {
    // The provider service owns URL validation.
  }
  return USAGE_KEY_PREFIX + md5(JSON.stringify([baseUrl, apiKey]));
}

export function getClaudeApiKeyUsageState(
  value: Record<string, ClaudeApiKeyUsageState>,
  account: ClaudeAccount,
): ClaudeApiKeyUsageState | undefined {
  const key = usageKey(account);
  return key ? value[key] : undefined;
}

export function setClaudeApiKeyUsageStateForAccount(
  value: Record<string, ClaudeApiKeyUsageState>,
  account: ClaudeAccount,
  state: ClaudeApiKeyUsageState,
): Record<string, ClaudeApiKeyUsageState> {
  const key = usageKey(account);
  return key ? { ...value, [key]: state } : value;
}
