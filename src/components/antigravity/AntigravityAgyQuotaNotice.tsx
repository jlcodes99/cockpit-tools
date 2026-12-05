import { AlertTriangle, Info, Settings2 } from 'lucide-react';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import type { AgyQuotaCheck } from '../../types/account';

const regionReason = 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE';
const labels: Record<string, string> = {
  [regionReason]: 'accounts.agyQuota.regionIneligible',
  ANTIGRAVITY_QUOTA_CLI_REQUIRED: 'accounts.agyQuota.cliRequired',
  ANTIGRAVITY_QUOTA_CLI_OUTDATED: 'accounts.agyQuota.cliOutdated',
  ANTIGRAVITY_QUOTA_AUTH_REQUIRED: 'accounts.agyQuota.authRequired',
  invalid_grant: 'accounts.status.authInvalid',
  VALIDATION_REQUIRED: 'accounts.status.needsReauth',
  SUBSCRIPTION_REQUIRED: 'accounts.agyQuota.subscriptionRequired',
  ANTIGRAVITY_QUOTA_CLI_IDENTITY_MISMATCH: 'accounts.agyQuota.identityMismatch',
  ANTIGRAVITY_QUOTA_CLI_IO: 'accounts.agyQuota.cliIo',
  ANTIGRAVITY_QUOTA_CLI_TIMEOUT: 'accounts.agyQuota.cliTimeout',
  ANTIGRAVITY_QUOTA_CLI_INVALID_RESPONSE: 'accounts.agyQuota.invalidResponse',
};

export function resolveAgyQuotaExplanation(
  check: AgyQuotaCheck | undefined,
  t: TFunction,
): string | null {
  const error = check?.error;
  if (!error) return null;
  if (error.reason === regionReason) {
    return t('accounts.agyQuota.regionExplanation');
  }
  const key = labels[error.reason];
  return key ? t(key) : null;
}

export function formatAgyQuotaClipboardText(
  check: AgyQuotaCheck | undefined,
  legacyMessage: string | undefined,
  t: TFunction,
): string {
  const parts: string[] = [];
  if (check?.error) {
    const header = [
      t('accounts.agyQuota.cliFailed'),
      check.error.exit_code != null
        ? t('accounts.agyQuota.exitCode', { code: check.error.exit_code })
        : null,
    ]
      .filter(Boolean)
      .join(' · ');
    parts.push(header);
    const explanation = resolveAgyQuotaExplanation(check, t);
    if (explanation) {
      parts.push(explanation);
    }
    if (check.error.detail?.trim()) {
      parts.push(`${t('accounts.agyQuota.originalError')}:\n${check.error.detail.trim()}`);
    }
    if (check.fallback_succeeded) {
      parts.push(t('accounts.agyQuota.legacyQuotaShown'));
    }
  }
  if (legacyMessage?.trim()) {
    parts.push(
      check?.error
        ? `${t('accounts.agyQuota.legacyFailed')}:\n${legacyMessage.trim()}`
        : legacyMessage.trim(),
    );
  }
  return parts.join('\n\n');
}

export function isHostAgyCliSetupReason(reason: string | undefined): boolean {
  return (
    reason === 'ANTIGRAVITY_QUOTA_CLI_REQUIRED' ||
    reason === 'ANTIGRAVITY_QUOTA_CLI_OUTDATED'
  );
}

export function shouldShowCardAgyQuotaError(
  check: AgyQuotaCheck | undefined,
  cliReady = false,
): boolean {
  if (!check?.error) return false;
  if (isHostAgyCliSetupReason(check.error.reason) && (check.fallback_succeeded || cliReady)) {
    return false;
  }
  return true;
}

export function AntigravityAgyQuotaNotice({
  check, openDetails, cliReady,
}: {
  check?: AgyQuotaCheck;
  openDetails: () => void;
  cliReady?: boolean;
}) {
  const { t } = useTranslation();
  if (!shouldShowCardAgyQuotaError(check, cliReady)) return null;
  const error = check!.error!;
  const label = t(labels[error.reason] ?? 'accounts.agyQuota.cliFailed');
  return (
    <button
      type="button"
      className="btn btn-secondary antigravity-agy-quota-notice"
      onClick={(event) => {
        event.stopPropagation();
        openDetails();
      }}
      title={label}
    >
      <AlertTriangle size={14} aria-hidden="true" />
      <span>{label}</span>
      <span>{t('accounts.agyQuota.details')}</span>
    </button>
  );
}

export function AntigravityAgyQuotaDetails({
  check,
  onOpenCliSetup,
}: {
  check: AgyQuotaCheck;
  onOpenCliSetup?: () => void;
}) {
  const { t } = useTranslation();
  const error = check.error;
  if (!error) return null;
  const explanation = resolveAgyQuotaExplanation(check, t);
  const rawDetail = error.detail?.trim();
  const canOpenSetup = isHostAgyCliSetupReason(error.reason) && Boolean(onOpenCliSetup);

  return (
    <section className="antigravity-agy-quota-details">
      <div className="antigravity-agy-quota-summary">
        <div className="antigravity-agy-quota-summary-header">
          <div className="antigravity-agy-quota-summary-title">
            <AlertTriangle size={15} aria-hidden="true" />
            <strong>{t('accounts.agyQuota.cliFailed')}</strong>
          </div>
          {error.exit_code != null && (
            <span className="antigravity-agy-quota-exit-code">
              {t('accounts.agyQuota.exitCode', { code: error.exit_code })}
            </span>
          )}
        </div>
        {explanation && (
          <p className="antigravity-agy-quota-explanation">{explanation}</p>
        )}
        {canOpenSetup && (
          <div className="antigravity-cli-details-setup-action">
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={onOpenCliSetup}
            >
              <Settings2 size={14} aria-hidden="true" />
              <span>{t('accounts.agyQuota.install.setupFromErrorAction')}</span>
            </button>
          </div>
        )}
      </div>
      {rawDetail && (
        <div className="antigravity-agy-quota-raw">
          <span className="antigravity-agy-quota-section-label">
            {t('accounts.agyQuota.originalError')}
          </span>
          <pre className="antigravity-agy-quota-raw-code">{rawDetail}</pre>
        </div>
      )}
      {check.fallback_succeeded && (
        <div className="antigravity-agy-quota-fallback-note">
          <Info size={14} aria-hidden="true" />
          <p>{t('accounts.agyQuota.legacyQuotaShown')}</p>
        </div>
      )}
    </section>
  );
}
