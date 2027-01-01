import { getLocalOffsetMinutes } from './localTimeZone';
import getAntigravityTierBadge, { type AntigravitySubscriptionTier, type AntigravityTierBadge } from './antigravityTier.mjs';
import type { TFunction } from 'i18next';
import { Account, AgyCliDiagnostic, QuotaData } from '../types/account';
import {
  AUTH_RECOMMENDED_LABELS,
  getAntigravityDisplayModelsFromQuota,
  getAntigravityModelDisplayName,
} from './antigravityModels';

export const UNIFIED_OAUTH_CLIENT_KEY = 'antigravity_unified';
export const FLEXIBLE_API_SCOPE = 'https://www.googleapis.com/auth/flexible-api';

export function isAntigravityUnifiedOAuth(account?: Account | null): boolean {
  if (!account) return false;
  if (account.token?.oauth_client_key?.trim().toLowerCase() === UNIFIED_OAUTH_CLIENT_KEY) return true;
  const scopes = account.token?.granted_scopes?.trim().toLowerCase();
  return Boolean(scopes && scopes.split(/\s+/).some((scope) => scope === FLEXIBLE_API_SCOPE));
}

export function isAntigravityQuotaUnsupported(account?: Account | null): boolean {
  return Boolean(
    account?.quota?.quota_unsupported
    || account?.agy_quota_check?.error?.reason === 'ANTIGRAVITY_QUOTA_UNSUPPORTED'
    || account?.quota_error?.reason === 'ANTIGRAVITY_QUOTA_UNSUPPORTED',
  );
}

export function getAntigravityQuotaRefreshError(account: Account) {
  const error = account.quota_error;
  const check = account.agy_quota_check;
  if (!error?.message || check?.fallback_succeeded) return undefined;
  if (
    error.reason === 'ANTIGRAVITY_QUOTA_UNSUPPORTED' ||
    check?.error?.reason === 'ANTIGRAVITY_QUOTA_UNSUPPORTED'
  ) return undefined;

  // Older versions could save a missing CLI as the account's quota error.
  if (!check && (
    error.reason === 'ANTIGRAVITY_QUOTA_CLI_REQUIRED' ||
    error.reason === 'ANTIGRAVITY_QUOTA_CLI_OUTDATED'
  )) return undefined;

  if (!check?.error && account.quota?.models?.length && (
    error.reason === 'SUBSCRIPTION_REQUIRED' || error.message.includes('valid license')
  )) return undefined;

  return error;
}

export function isAgyUserinfoConnectionClosed(account: Account): boolean {
  const error = account.agy_quota_check?.error;
  return error?.reason === 'ANTIGRAVITY_QUOTA_CLI_USERINFO_CONNECTION_CLOSED' ||
    (error?.reason === 'ANTIGRAVITY_QUOTA_CLI_FAILED' &&
      /https:\/\/www\.googleapis\.com\/oauth2\/v2\/userinfo"?: EOF\s*$/im.test(error.detail ?? ''));
}

export function formatAgyCliDiagnostic(cli: AgyCliDiagnostic, t: TFunction, configuredPath = false): string {
  const unknown = t('common.unknown');
  return [
    t('accounts.agyQuota.diagnosticVersion', { value: cli.version ?? unknown }),
    t(configuredPath ? 'accounts.agyQuota.diagnosticConfiguredPath' : 'accounts.agyQuota.diagnosticPath',
      { value: cli.path ?? unknown }),
    t('accounts.agyQuota.diagnosticProxy', { value: t(`accounts.agyQuota.proxySource.${cli.proxy_source}`) }),
  ].join('\n');
}

export const DISPLAY_MODEL_ORDER = [
  ...AUTH_RECOMMENDED_LABELS.map((label) => ({ ids: [label], label })),
];

const MODEL_MATCH_REPLACEMENTS: Record<string, string> = {
  'gemini-3-pro-high': 'gemini-3.1-pro-high',
  'gemini-3-pro-low': 'gemini-3.1-pro-low',
  'claude-sonnet-4-5': 'claude-sonnet-4-6',
  'claude-sonnet-4-5-thinking': 'claude-sonnet-4-6',
  'claude-opus-4-5-thinking': 'claude-opus-4-6-thinking',
};

const normalizeModelForMatch = (value: string): string => {
  const normalized = value.trim().toLowerCase();
  if (!normalized) return '';
  return MODEL_MATCH_REPLACEMENTS[normalized] || normalized;
};

export function matchModelName(modelName: string, target: string): boolean {
  const left = normalizeModelForMatch(modelName);
  const right = normalizeModelForMatch(target);
  if (!left || !right) return false;
  return left === right || left.startsWith(`${right}-`) || right.startsWith(`${left}-`);
}

export { getAntigravityTierBadge, type AntigravitySubscriptionTier, type AntigravityTierBadge };

export function getSubscriptionTier(quota?: Pick<QuotaData, 'subscription_tier'>): AntigravitySubscriptionTier {
  return getAntigravityTierBadge(quota).tier;
}

/**
 * 判定账号是否属于 GCP ToS 体系（服务端挂在共享 'aicode-consumers' 项目）。
 * quota 上已沉淀的 is_gcp_tos 优先，回退到 token 上同步的标记。
 */
export function isGcpTosAccount(account?: Account | null): boolean {
  if (!account) return false;
  if (account.quota?.is_gcp_tos != null) return account.quota.is_gcp_tos;
  return account.token?.is_gcp_tos === true;
}

/** 取账号的 GCP / Enterprise 项目 ID（quota 优先，回退 token）。 */
export function getAccountProjectId(account?: Account | null): string | undefined {
  if (!account) return undefined;
  return account.quota?.project_id || account.token?.project_id || undefined;
}

export function getQuotaClass(percentage: number): string {
  if (percentage >= 70) return 'high';
  if (percentage >= 30) return 'medium';
  return 'low';
}

type Translate = (key: string, options?: Record<string, unknown>) => string;

export function formatResetTime(resetTime: string, t: Translate, nowMs: number = Date.now()): string {
  if (!resetTime) return '';
  try {
    const reset = new Date(resetTime);
    if (Number.isNaN(reset.getTime())) return '';
    const diffMs = reset.getTime() - nowMs;
    if (diffMs <= 0) return t('common.shared.quota.resetDone');

    const totalMinutes = Math.floor(diffMs / (1000 * 60));
    const days = Math.floor(totalMinutes / (60 * 24));
    const hours = Math.floor((totalMinutes % (60 * 24)) / 60);
    const minutes = totalMinutes % 60;

    let parts = [];
    if (days > 0) parts.push(`${days}d`);
    if (hours > 0) parts.push(`${hours}h`);
    if (minutes > 0) parts.push(`${minutes}m`);
    
    // If less than 1 minute but positive, show 1m or <1m. Let's use 1m for simplicity or <1m
    if (parts.length === 0) return '<1m';
    
    return parts.join(' ');
  } catch {
    return '';
  }
}

export function formatResetTimeAbsolute(resetTime: string): string {
  if (!resetTime) return '';
  const reset = new Date(resetTime);
  if (Number.isNaN(reset.getTime())) return '';
  const shifted = new Date(reset.getTime() + getLocalOffsetMinutes(reset) * 60_000);
  const pad = (value: number) => String(value).padStart(2, '0');
  const month = pad(shifted.getUTCMonth() + 1);
  const day = pad(shifted.getUTCDate());
  const hours = pad(shifted.getUTCHours());
  const minutes = pad(shifted.getUTCMinutes());
  return `${month}/${day} ${hours}:${minutes}`;
}

export function formatResetTimeDisplay(resetTime: string, t: Translate, nowMs: number = Date.now()): string {
  const resetDone = t('common.shared.quota.resetDone');
  const relative = formatResetTime(resetTime, t, nowMs);
  const absolute = formatResetTimeAbsolute(resetTime);
  if (!relative && !absolute) return '';
  if (relative === resetDone) return relative;
  // If we have both, return "relative (absolute)"
  // If only one, return that one
  if (relative && absolute) {
    return `${relative} (${absolute})`;
  }
  return relative || absolute;
}

export function getDisplayModels(quota?: QuotaData) {
  return getAntigravityDisplayModelsFromQuota(quota);
}

export function getModelShortName(name: string): string {
  return getAntigravityModelDisplayName(name);
}
