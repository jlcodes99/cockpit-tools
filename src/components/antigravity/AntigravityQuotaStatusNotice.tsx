import { AlertTriangle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { hasSavedQuota, quotaIssue } from '../../utils/antigravityQuotaIssue';
import type { Account } from '../../types/account';
import { getAntigravityQuotaRefreshError, isAntigravityQuotaUnsupported, isAntigravityUnifiedOAuth } from '../../utils/account';

export function isLegacyLogin(account: Account) {
  return !account.pending_oauth && !isAntigravityUnifiedOAuth(account)
    && (account.token?.oauth_client_key === 'antigravity_enterprise'
      || !!account.token?.granted_scopes?.split(/\s+/).includes('https://www.googleapis.com/auth/aicode'));
}

export function canSwitchQuotaMethod(account: Account) {
  if (account.pending_oauth) return false;
  const q = account.quota;
  return Boolean(account.direct_quota || quotaIssue(account) || q?.quota_data_stale ||
    isAntigravityQuotaUnsupported(account) || !hasSavedQuota(account));
}

export function previousQuotaTime(account: Account) {
  const quota = account.quota;
  if (!quota || !hasSavedQuota(account)) return;
  const check = account.agy_quota_check;
  if (quota.quota_data_stale) return quota.quota_summary_updated_at || quota.last_updated;
  if (check && (!check.error || check.fallback_succeeded)) return;
  const failedAt = check ? check.started_at / 1_000_000 : getAntigravityQuotaRefreshError(account)?.timestamp;
  if (failedAt && failedAt >= quota.last_updated) return quota.last_updated;
}

export function AntigravityQuotaStatusNotice({ account, onDetails, onMethods, formatDate }: {
  account: Account;
  onDetails: () => void;
  onMethods?: () => void;
  formatDate?: (time: number) => string;
}) {
  const { t } = useTranslation();
  if (account.pending_oauth) return null;
  const issue = quotaIssue(account);
  const key = issue?.kind === 'temporary' ? undefined : issue?.key;
  const direct = account.direct_quota;
  if (!key && !(onMethods && direct)) return null;
  const label = key && t(key);
  const previous = key && previousQuotaTime(account);
  const saved = key === 'accounts.status.needsReauth' && isLegacyLogin(account);
  return (
    <div className="antigravity-query-notice" onClick={event => event.stopPropagation()}>
      {saved && <span>{t('common.shared.oauth.accountSaved')}</span>}
      {label && <button type="button" className="btn btn-ghost btn-sm antigravity-agy-notice"
        title={label + ' · ' + t('accounts.actions.viewDetails')} onClick={onDetails}>
        <AlertTriangle size={12} aria-hidden="true" />
        <span>{label}</span>
      </button>}
      {onMethods && (direct || issue?.kind !== 'environment') && (
        <button type="button" className={`btn btn-ghost btn-sm${direct ? ' antigravity-direct-notice' : ''}`} onClick={onMethods}>
          {t(direct ? 'accounts.agyQuota.directRisk' : 'accounts.agyQuota.methods')}
        </button>
      )}
      {previous && formatDate ? (
        <span className="antigravity-query-time">{t('common.shared.quota.lastSuccessfulQuery', { time: formatDate(previous) })}</span>
      ) : null}
    </div>
  );
}
