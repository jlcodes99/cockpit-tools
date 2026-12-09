import { AlertTriangle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { Account } from '../../types/account';
import { isAgyUserinfoConnectionClosed } from '../../utils/account';

export function AntigravityQuotaStatusNotice({ account, onDetails }: {
  account: Account;
  onDetails: () => void;
}) {
  const { t } = useTranslation();
  const check = account.agy_quota_check;
  const reason = check ? check.error?.reason : account.quota_error?.reason;
  if (isAgyUserinfoConnectionClosed(account)) {
    const label = t('accounts.agyQuota.userinfoConnectionClosed');
    return (
      <button type="button" className="btn btn-ghost btn-sm antigravity-agy-notice"
        title={label} onClick={(event) => { event.stopPropagation(); onDetails(); }}>
        <AlertTriangle size={12} aria-hidden="true" />
        <span>{label}</span>
      </button>
    );
  }
  if (reason !== 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE') return null;

  const label = t('accounts.agyQuota.regionIneligible');
  return (
    <span className="status-pill warning antigravity-agy-notice" title={label}>
      <AlertTriangle size={12} aria-hidden="true" />
      <span>{label}</span>
    </span>
  );
}
