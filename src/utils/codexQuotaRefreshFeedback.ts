import { proxyErrorKey } from '../services/codexAccountProxyService';
import type { CodexAccount } from '../types/codex';
import { getCodexAccountQuotaError, getLocalCodexProxyErrorCode } from './codexProxyRuntimeError';
import type { TFunction } from 'i18next';

type RefreshMessage = { text: string; tone?: 'error' | 'success' } | null;

export type CodexAccountRefreshBaseline = {
  usageUpdatedAt: number | null;
  tokenGeneration: number | null;
  tokenUpdatedAt: number | null;
  hadQuotaError: boolean;
  apiKeyUsageUpdatedAt: number | null;
};

export type CodexAccountRefreshMessage = {
  text: string;
  tone: 'error' | 'success';
  baseline?: CodexAccountRefreshBaseline;
};

export type CodexAccountRefreshState = 'pending' | CodexAccountRefreshMessage;
export type CodexAccountRefreshOutcome = { ok: true } | { ok: false; error: unknown };

export type CodexRefreshReconcileAccount = Pick<
  CodexAccount,
  'id' | 'usage_updated_at' | 'token_generation' | 'token_updated_at' | 'quota_error'
>;

export type CodexRefreshReconcileApiKeyUsage = {
  loading?: boolean;
  summary?: unknown;
  error?: string;
  unavailable?: boolean;
  updatedAt?: number;
};

function toFiniteTimestamp(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

function hasNumericAdvanced(current: number | null | undefined, baseline: number | null): boolean {
  const next = toFiniteTimestamp(current);
  if (next === null) return false;
  return baseline === null || next > baseline;
}

export function captureCodexAccountRefreshBaseline(
  account?: CodexRefreshReconcileAccount | null,
  apiKeyUsage?: CodexRefreshReconcileApiKeyUsage | null,
): CodexAccountRefreshBaseline {
  return {
    usageUpdatedAt: toFiniteTimestamp(account?.usage_updated_at),
    tokenGeneration: toFiniteTimestamp(account?.token_generation),
    tokenUpdatedAt: toFiniteTimestamp(account?.token_updated_at),
    hadQuotaError: Boolean(getCodexAccountQuotaError(account?.quota_error)),
    apiKeyUsageUpdatedAt: toFiniteTimestamp(apiKeyUsage?.updatedAt),
  };
}

export function shouldClearStaleCodexRefreshError(
  message: CodexAccountRefreshMessage,
  account: CodexRefreshReconcileAccount | undefined,
  apiKeyUsage?: CodexRefreshReconcileApiKeyUsage | null,
): boolean {
  if (message.tone !== 'error') return false;
  if (!account) return true;
  const baseline = message.baseline;
  if (!baseline) return false;

  const hasCurrentQuotaError = Boolean(getCodexAccountQuotaError(account.quota_error));
  if (baseline.hadQuotaError && !hasCurrentQuotaError) return true;
  if (!hasCurrentQuotaError && hasNumericAdvanced(account.usage_updated_at, baseline.usageUpdatedAt)) {
    return true;
  }
  if (
    hasNumericAdvanced(account.token_generation, baseline.tokenGeneration) ||
    hasNumericAdvanced(account.token_updated_at, baseline.tokenUpdatedAt)
  ) {
    return true;
  }
  if (
    apiKeyUsage &&
    !apiKeyUsage.loading &&
    !apiKeyUsage.error &&
    !apiKeyUsage.unavailable &&
    apiKeyUsage.summary !== undefined &&
    hasNumericAdvanced(apiKeyUsage.updatedAt, baseline.apiKeyUsageUpdatedAt)
  ) {
    return true;
  }
  return false;
}

export function pruneStaleCodexRefreshStates(
  states: Map<string, CodexAccountRefreshState>,
  accounts: readonly CodexRefreshReconcileAccount[],
  apiKeyUsageMap?: Record<string, CodexRefreshReconcileApiKeyUsage | undefined>,
): Map<string, CodexAccountRefreshState> {
  if (states.size === 0) return states;
  const accountsById = new Map<string, CodexRefreshReconcileAccount>();
  for (const account of accounts) accountsById.set(account.id, account);

  let next: Map<string, CodexAccountRefreshState> | null = null;
  for (const [accountId, state] of states) {
    if (state === 'pending') continue;
    const account = accountsById.get(accountId);
    const shouldDrop =
      !account ||
      (state.tone === 'error' &&
        shouldClearStaleCodexRefreshError(state, account, apiKeyUsageMap?.[accountId]));
    if (shouldDrop) {
      next ??= new Map(states);
      next.delete(accountId);
    }
  }
  return next ?? states;
}

function getLocalRefreshErrorKey(error: unknown): string | null {
  const code = getLocalCodexProxyErrorCode(error instanceof Error ? error.message : String(error));
  return code ? proxyErrorKey(code, 'probeFailed') : null;
}

export async function getCodexAccountRefreshFeedback(
  refresh: () => Promise<CodexAccountRefreshOutcome | undefined>,
  t: TFunction,
): Promise<CodexAccountRefreshMessage | null> {
  let outcome: CodexAccountRefreshOutcome | undefined;
  try {
    outcome = await refresh();
  } catch (error) {
    outcome = { ok: false, error };
  }
  if (!outcome) return null;
  if (outcome.ok) return { text: t('common.shared.refreshSuccess'), tone: 'success' };

  const localErrorKey = getLocalRefreshErrorKey(outcome.error);
  return {
    text: t('common.shared.refreshFailed', {
      error: localErrorKey
        ? t(localErrorKey)
        : String(outcome.error).replace(/^Error:\s*/, '').trim(),
    }),
    tone: 'error',
  };
}

/** Manual refresh must surface local failures without turning them into account errors. */
export async function refreshCodexQuotaWithFeedback(
  refresh: () => Promise<unknown>,
  translate: (key: string) => string,
  setMessage: (message: RefreshMessage) => void,
): Promise<void> {
  setMessage(null);
  try {
    await refresh();
  } catch (error) {
    const key = getLocalRefreshErrorKey(error);
    if (key) setMessage({ text: translate(key), tone: 'error' });
    // Existing callers still receive the failure; cached account/quota data stays untouched.
    throw error;
  }
}
