import { useTranslation } from 'react-i18next';
import { PlatformInstancesContent } from '../components/platform/PlatformInstancesContent';
import { useCursorInstanceStore } from '../stores/useCursorInstanceStore';
import { useCursorAccountStore } from '../stores/useCursorAccountStore';
import type { CursorAccount } from '../types/cursor';
import { getCursorPlanPresentation } from '../presentation/editorPlanBadge';
import { usePlatformRuntimeSupport } from '../hooks/usePlatformRuntimeSupport';
import {
  buildCursorAccountPresentation,
  buildQuotaPreviewLines,
} from '../presentation/platformAccountPresentation';

interface CursorInstancesContentProps {
  accountsForSelect?: CursorAccount[];
}

export function CursorInstancesContent({
  accountsForSelect,
}: CursorInstancesContentProps = {}) {
  const { t } = useTranslation();
  const instanceStore = useCursorInstanceStore();
  const { accounts: storeAccounts, fetchAccounts } = useCursorAccountStore();
  const sourceAccounts = accountsForSelect ?? storeAccounts;
  const isSupportedPlatform = usePlatformRuntimeSupport('desktop');

  const renderCursorQuotaPreview = (account: CursorAccount) => {
    const presentation = buildCursorAccountPresentation(account, t);
    const lines = buildQuotaPreviewLines(presentation.quotaItems, 3);
    if (lines.length === 0) {
      return <span className="account-quota-empty">{t('instances.quota.empty', '暂无配额缓存')}</span>;
    }
    return (
      <div className="account-quota-preview">
        {lines.map((line) => (
          <span className="account-quota-item" key={line.key}>
            <span className={`quota-dot ${line.quotaClass}`} />
            <span className={`quota-text ${line.quotaClass}`}>{line.text}</span>
          </span>
        ))}
      </div>
    );
  };

  return (
    <PlatformInstancesContent<CursorAccount>
      instanceStore={instanceStore}
      accounts={sourceAccounts}
      fetchAccounts={fetchAccounts}
      renderAccountQuotaPreview={renderCursorQuotaPreview}
      renderAccountBadge={(account) => {
        const { label, className } = getCursorPlanPresentation(account);
        return <span className={`tier-badge account-picker-plan ${className}`} title={label}>{label}</span>;
      }}
      getAccountSearchText={(account) => {
        const presentation = buildCursorAccountPresentation(account, t);
        return `${presentation.displayName} ${presentation.planLabel}`;
      }}
      appType="cursor"
      isSupported={isSupportedPlatform}
      unsupportedTitleKey="common.shared.instances.unsupported.title"
      unsupportedTitleDefault="暂不支持当前系统"
      unsupportedDescKey="cursor.instances.unsupported.descPlatform"
      unsupportedDescDefault="Grok Build 应用多开仅支持 macOS、Windows 和 Linux。"
    />
  );
}
