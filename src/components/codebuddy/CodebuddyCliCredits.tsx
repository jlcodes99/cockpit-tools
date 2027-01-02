import { AlarmClock, AlertCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { cliCreditGroups } from '../../presentation/codebuddyCli';
import type { WorkbuddyCliCredits } from '../../types/codexLocalAccess';
import { CodebuddyQuotaCreditsSummary } from '../codebuddy-suite/CodebuddyQuotaCreditsSummary';
import { cliCreditWarning } from '../workbuddy/WorkbuddyCliCreditSummary';

export function CodebuddyCliCredits({ credits, table, onUsage }: { credits: WorkbuddyCliCredits; table: boolean; onUsage?: () => void }) {
  const { t, i18n } = useTranslation();
  const { expiring24h, nextExpiryAt, remaining } = credits;
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const busy = credits.queued || credits.refreshing;
  const warning = cliCreditWarning(credits, t);
  const cached = credits.stale || (credits.error && credits.error !== 'queue_timeout');
  const expiry = nextExpiryAt != null ? t('workbuddy.credits.nearestExpiry', {
    time: new Date(nextExpiryAt).toLocaleString(locale),
  }) : undefined;
  const badge = expiring24h != null && expiring24h > 0 ? (
    <span className="workbuddy-expiring-badge cb-cli-expiry" title={expiry}>
      <AlarmClock size={13} aria-hidden="true" />
      {t('workbuddy.credits.expiringSoon', { amount: expiring24h.toLocaleString(locale, { maximumFractionDigits: 2 }) })}
    </span>
  ) : null;
  return (
    <div className="cb-cli-quota" aria-busy={busy}>
      {remaining != null && (
        <CodebuddyQuotaCreditsSummary groups={cliCreditGroups(credits, t)} balance={remaining}
          balanceTag={badge} onUsage={onUsage} table={table} />
      )}
      {remaining == null && onUsage && (
        <button type="button" className="btn btn-sm workbuddy-credit-link" aria-haspopup="dialog" onClick={onUsage}>
          {t('workbuddy.credits.usage')}
        </button>
      )}
      {expiry && !table && <span className="cb-cli-time" title={expiry}>{expiry}</span>}
      {busy ? (
        <span className="cb-cli-time" role="status">
          {t(credits.queued ? 'codex.apiService.workbuddyCli.creditQueued' : 'codex.apiService.workbuddyCli.creditRefreshing')}
        </span>
      ) : warning ? (
        <span className="wb-cli-credit-warning" role="status">
          <AlertCircle size={14} aria-hidden="true" />
          {remaining != null && cached && credits.error ? t('common.shared.quota.cachedData') + ' · ' : ''}{warning}
        </span>
      ) : remaining == null && <span className="quota-empty">{t('codex.apiService.workbuddyCli.creditPending')}</span>}
    </div>
  );
}
