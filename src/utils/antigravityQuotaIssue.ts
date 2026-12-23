import type { Account } from '../types/account';
import { getAntigravityQuotaRefreshError, isAgyUserinfoConnectionClosed, isAntigravityQuotaUnsupported } from './account';

type Issue = {
  kind: 'account' | 'environment' | 'unsupported' | 'temporary';
  key: string;
};

// Only explicit account and local setup errors need a persistent action.
// Keep unknown failures available for diagnosis without inferring loss of access.
export function classifyQuotaFailure(error: unknown): Issue {
  const reason = String(error).replace(/^Error:\s*/, '').replace(/^Account error:\s*/, '').trim();
  switch (reason) {
    case 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE': return { kind: 'account', key: 'accounts.agyQuota.regionIneligible' };
    case 'VALIDATION_REQUIRED': return { kind: 'account', key: 'accounts.status.needsReauth' };
    case 'TOS_VIOLATION': return { kind: 'account', key: 'wakeup.errorUi.tosViolationTitle' };
    case 'SUBSCRIPTION_REQUIRED': return { kind: 'account', key: 'accounts.agyQuota.subscriptionRequired' };
    case 'PERMISSION_DENIED': return { kind: 'account', key: 'accounts.agyQuota.quotaDenied' };
    case 'invalid_grant':
    case 'invalid_token':
    case 'ANTIGRAVITY_QUOTA_AUTH_REQUIRED': return { kind: 'account', key: 'common.shared.quota.authExpired' };
    case 'ANTIGRAVITY_QUOTA_CLI_IDENTITY_MISMATCH': return { kind: 'environment', key: 'accounts.agyQuota.identityMismatch' };
    case 'ANTIGRAVITY_QUOTA_CLI_REQUIRED': return { kind: 'environment', key: 'accounts.agyQuota.cliRequired' };
    case 'ANTIGRAVITY_QUOTA_CLI_OUTDATED': return { kind: 'environment', key: 'accounts.agyQuota.cliOutdated' };
    case 'ANTIGRAVITY_QUOTA_UNSUPPORTED': return { kind: 'unsupported', key: 'accounts.agyQuota.unsupportedShort' };
    case 'ANTIGRAVITY_QUOTA_CLI_TIMEOUT': return { kind: 'temporary', key: 'accounts.agyQuota.timeout' };
    case 'ANTIGRAVITY_QUOTA_CLI_USERINFO_CONNECTION_CLOSED': return { kind: 'temporary', key: 'accounts.agyQuota.userinfoConnectionClosed' };
    default: return { kind: 'temporary', key: reason.startsWith('ANTIGRAVITY_QUOTA_CLI_')
      ? 'accounts.agyQuota.queryFailed' : 'common.shared.quota.queryFailed' };
  }
}

export function quotaIssue(account: Account): Issue | undefined {
  if (account.pending_oauth) return;
  const check = account.agy_quota_check;
  if (check) {
    const error = check.error;
    if (!error || (check.fallback_succeeded && error.reason !== 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE')) return;
    if (error.validation_url && error.reason !== 'TOS_VIOLATION') return classifyQuotaFailure('VALIDATION_REQUIRED');
    return classifyQuotaFailure(isAgyUserinfoConnectionClosed(account)
      ? 'ANTIGRAVITY_QUOTA_CLI_USERINFO_CONNECTION_CLOSED' : error.reason);
  }
  const error = getAntigravityQuotaRefreshError(account);
  if (error?.validation_url && error.reason !== 'TOS_VIOLATION') return classifyQuotaFailure('VALIDATION_REQUIRED');
  if (error) return classifyQuotaFailure(error.reason ?? error.message);
  if (isAntigravityQuotaUnsupported(account)) return classifyQuotaFailure('ANTIGRAVITY_QUOTA_UNSUPPORTED');
}

export function hasSavedQuota(account?: Account) {
  const quota = account?.quota;
  return !!quota && !quota.is_forbidden && Boolean(
    quota.models?.length || quota.quota_summary_groups?.some(group => group.windows?.length),
  );
}

export function quotaRefreshFeedback(account?: Account) {
  return hasSavedQuota(account) ? 'common.codexUsage.refreshFailed' : 'common.codexUsage.accountRefreshFailed';
}

type RefreshMessage = { text: string; tone?: 'error' } | null;

export function brieflyShowQuotaMessage(
  setMessage: (value: RefreshMessage | ((previous: RefreshMessage) => RefreshMessage)) => void,
  text: string,
) {
  const notice = { text };
  setMessage(notice);
  window.setTimeout(() => setMessage(current => current === notice ? null : current), 3000);
}
