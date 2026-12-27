import { useTranslation } from 'react-i18next';
import { getPlatformPlanBadge, platformPlanBadgeClasses } from '../../presentation/platformPlanBadge';
import type { CodebuddySuiteAccountBase } from '../../types/codebuddy-suite';
import type { TraeAccount, TraeAccountPlatformId } from '../../types/trae';
import type { QoderAccount } from '../../types/qoder';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../../utils/privacy';

type AccountProps =
  | { platform: 'workbuddy' | 'workbuddy_ai' | 'minimaxcode'; account: CodebuddySuiteAccountBase }
  | { platform: TraeAccountPlatformId; account: TraeAccount }
  | { platform: 'qoder_cn'; account: QoderAccount };

export function CheckinAccountIdentity({ platform, account, name }: AccountProps & { name: string }) {
  const { t } = useTranslation();
  const label = maskSensitiveValue(name, isPrivacyModeEnabledByDefault()) || t('common.unknown');
  const plan = getPlatformPlanBadge(platform, account, t);
  return (
    <div className="checkin-account-info">
      <div className="checkin-account-name-row">
        <span className="checkin-account-name" dir="auto" title={label}>{label}</span>
        <span className={platformPlanBadgeClasses(platform, plan.className)} title={plan.title || plan.label}>
          {plan.label}
        </span>
      </div>
    </div>
  );
}
