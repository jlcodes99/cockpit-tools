import { AlertCircle, Clock3, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import type { WorkbuddyCliCredits } from '../../types/codexLocalAccess';
import './WorkbuddyCliCreditSummary.css';

const messages: Record<string, string> = {
  auth_required: 'authRequired',
  identity_mismatch: 'identityMismatch',
  identity_unverified: 'identityUnverified',
  profile_unavailable: 'profileUnavailable',
  quota_denied: 'creditDenied',
  unsupported: 'creditUnsupported',
  timeout: 'creditTimeout',
  busy: 'creditBusy',
  queue_timeout: 'creditQueueTimeout',
};

export function cliCreditWarning(credits: WorkbuddyCliCredits, t: TFunction) {
  return credits.error
    ? t('codex.apiService.workbuddyCli.' + (Object.prototype.hasOwnProperty.call(messages, credits.error) ? messages[credits.error] : 'creditFailed'))
    : credits.stale && credits.updatedAt != null ? t('codex.apiService.workbuddyCli.creditStale') : null;
}

export function WorkbuddyCliCreditSummary({ credits, onRefresh, compact = false }: {
  credits: WorkbuddyCliCredits;
  onRefresh: () => void;
  compact?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  const time = new Intl.DateTimeFormat(locale, {
    month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit',
  });
  const warning = cliCreditWarning(credits, t);
  const refresh = t('codex.apiService.workbuddyCli.creditRefresh');
  const busy = credits.queued || credits.refreshing;
  const status = credits.queued ? t('codex.apiService.workbuddyCli.creditQueued')
    : credits.refreshing ? t('codex.apiService.workbuddyCli.creditRefreshing') : null;
  const soon = credits.expiring24h;
  return (
    <div className={`wb-cli-credit${compact ? ' is-compact' : ''}`} aria-busy={busy}>
      <div className="wb-cli-credit-heading">
        <span>
          {t('codex.apiService.workbuddyCli.creditTitle')}
          {credits.remaining != null && (credits.stale || (credits.error && credits.error !== 'queue_timeout')) && (
            <> · {t('common.shared.quota.cachedData')}</>
          )}
        </span>
        <button type="button" onClick={onRefresh} className="wb-cli-credit-refresh"
          aria-label={status ?? refresh} title={status ?? refresh} disabled={busy}>
          {credits.queued ? <Clock3 size={13} aria-hidden="true" />
            : <RefreshCw size={13} aria-hidden="true" className={busy ? 'loading-spinner' : undefined} />}
          {status ?? t('common.refresh')}
        </button>
      </div>
      <div className="wb-cli-credit-value">
        {credits.remaining != null
          ? <strong dir="auto">{number.format(credits.remaining)}</strong>
          : <span>{busy || credits.error ? '—' : t('codex.apiService.workbuddyCli.creditPending')}</span>}
        {soon == null && credits.remaining != null && (
          <span className="wb-cli-credit-none">{t('workbuddy.credits.expiryHours')} · {t('workbuddy.credits.empty')}</span>
        )}
        {soon != null && <span className={soon > 0 ? 'wb-cli-credit-soon' : 'wb-cli-credit-none'}>
          {soon > 0 && <Clock3 size={12} aria-hidden="true" />}
          {t('workbuddy.credits.expiryHours')} <bdi>{number.format(soon)}</bdi>
        </span>}
      </div>
      {credits.nextExpiryAt != null && <span className="wb-cli-credit-time">
        {t('workbuddy.credits.nearestExpiry', { time: time.format(credits.nextExpiryAt) })}
      </span>}
      {credits.updatedAt != null && <span className="wb-cli-credit-time">
        {t('common.shared.quota.lastSuccessfulQuery', { time: time.format(credits.updatedAt) })}
      </span>}
      {warning && !busy && <span className="wb-cli-credit-warning" role="status">
        <AlertCircle size={13} aria-hidden="true" /> {warning}
      </span>}
    </div>
  );
}
