import { useTranslation } from 'react-i18next';
import { PlatformInstancesContent } from '../components/platform/PlatformInstancesContent';
import { useCodebuddyCnInstanceStore } from '../stores/useCodebuddyCnInstanceStore';
import { useCodebuddyCnAccountStore } from '../stores/useCodebuddyCnAccountStore';
import type { CodebuddyCnAccount } from '../types/codebuddy';
import {
  getCodebuddyAccountDisplayEmail,
  getCodebuddyUsage,
} from '../types/codebuddy';
import { getCodebuddySuitePlanBadge } from '../presentation/codebuddyPlanBadge';
import { usePlatformRuntimeSupport } from '../hooks/usePlatformRuntimeSupport';
import { DosageNotifyQuotaPreview } from '../components/platform/DosageNotifyQuotaPreview';

interface CodebuddyCnInstancesContentProps {
  accountsForSelect?: CodebuddyCnAccount[];
}

export function CodebuddyCnInstancesContent({
  accountsForSelect,
}: CodebuddyCnInstancesContentProps = {}) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language || 'zh-CN';
  const instanceStore = useCodebuddyCnInstanceStore();
  const { accounts: storeAccounts, fetchAccounts } = useCodebuddyCnAccountStore();
  const sourceAccounts = accountsForSelect ?? storeAccounts;
  const isSupportedPlatform = usePlatformRuntimeSupport('desktop');

  const renderCodebuddyCnQuotaPreview = (account: CodebuddyCnAccount) => {
    const usage = getCodebuddyUsage(account);
    return (
      <DosageNotifyQuotaPreview
        usage={usage}
        locale={locale}
        emptyText={t('instances.quota.empty', '暂无配额缓存')}
        normalText={t('codebuddy.usageNormal', '正常')}
        abnormalText={t('codebuddy.usageAbnormal', '异常')}
        abnormalDisplay="detail"
      />
    );
  };

  return (
    <PlatformInstancesContent<CodebuddyCnAccount>
      instanceStore={instanceStore}
      accounts={sourceAccounts}
      fetchAccounts={fetchAccounts}
      renderAccountQuotaPreview={renderCodebuddyCnQuotaPreview}
      renderAccountBadge={(account) => {
        const badge = getCodebuddySuitePlanBadge('codebuddy_cn', account);

        return (
          <div className="badge-group inline-flex items-center gap-1">
            <span className={`tier-badge account-picker-plan ${badge.className}`} title={badge.label}>{badge.label}</span>
          </div>
        );
      }}
      getAccountSearchText={(account) => `${getCodebuddyAccountDisplayEmail(account)} ${getCodebuddySuitePlanBadge('codebuddy_cn', account).label}`}
      appType="codebuddy_cn"
      isSupported={isSupportedPlatform}
      unsupportedTitleKey="common.shared.instances.unsupported.title"
      unsupportedTitleDefault="暂不支持当前系统"
      unsupportedDescKey="codebuddyCn.instances.unsupported.descPlatform"
      unsupportedDescDefault="WorkBuddy Code CN 应用多开仅支持 macOS、Windows 和 Linux。"
    />
  );
}
