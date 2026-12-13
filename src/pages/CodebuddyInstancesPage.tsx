import { useTranslation } from 'react-i18next';
import { PlatformInstancesContent } from '../components/platform/PlatformInstancesContent';
import { useCodebuddyInstanceStore } from '../stores/useCodebuddyInstanceStore';
import { useCodebuddyAccountStore } from '../stores/useCodebuddyAccountStore';
import type { CodebuddyAccount } from '../types/codebuddy';
import {
  getCodebuddyAccountDisplayEmail,
  getCodebuddyUsage,
} from '../types/codebuddy';
import { getCodebuddySuitePlanBadge } from '../presentation/codebuddyPlanBadge';
import { usePlatformRuntimeSupport } from '../hooks/usePlatformRuntimeSupport';
import { DosageNotifyQuotaPreview } from '../components/platform/DosageNotifyQuotaPreview';

interface CodebuddyInstancesContentProps {
  accountsForSelect?: CodebuddyAccount[];
}

export function CodebuddyInstancesContent({
  accountsForSelect,
}: CodebuddyInstancesContentProps = {}) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language || 'zh-CN';
  const instanceStore = useCodebuddyInstanceStore();
  const { accounts: storeAccounts, fetchAccounts } = useCodebuddyAccountStore();
  const sourceAccounts = accountsForSelect ?? storeAccounts;
  const isSupportedPlatform = usePlatformRuntimeSupport('desktop');

  const renderCodebuddyQuotaPreview = (account: CodebuddyAccount) => {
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
    <PlatformInstancesContent<CodebuddyAccount>
      instanceStore={instanceStore}
      accounts={sourceAccounts}
      fetchAccounts={fetchAccounts}
      renderAccountQuotaPreview={renderCodebuddyQuotaPreview}
      renderAccountBadge={(account) => {
        const badge = getCodebuddySuitePlanBadge('codebuddy', account);
        return <span className={`tier-badge account-picker-plan ${badge.className}`} title={badge.label}>{badge.label}</span>;
      }}
      getAccountSearchText={(account) => `${getCodebuddyAccountDisplayEmail(account)} ${getCodebuddySuitePlanBadge('codebuddy', account).label}`}
      appType="codebuddy"
      isSupported={isSupportedPlatform}
      unsupportedTitleKey="common.shared.instances.unsupported.title"
      unsupportedTitleDefault="暂不支持当前系统"
      unsupportedDescKey="codebuddy.instances.unsupported.descPlatform"
      unsupportedDescDefault="CodeBuddy 应用多开仅支持 macOS、Windows 和 Linux。"
    />
  );
}
