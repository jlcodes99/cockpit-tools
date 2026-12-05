import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { DiagnosticDialog, DiagnosticStatus, DiagnosticText } from '../DiagnosticDialog';

export interface DosageNotifyUsage {
  dosageNotifyCode?: string;
  dosageNotifyZh?: string;
  dosageNotifyEn?: string;
  isNormal: boolean;
}

interface DosageNotifyUsageStatusProps {
  usage: DosageNotifyUsage;
  locale: string;
  accountLabel: string;
  accountBadge: ReactNode;
  normalText: string;
  abnormalText: string;
  viewDetailText: string;
  detailTitle: string;
  accountText: string;
  classPrefix: string;
}

export function DosageNotifyUsageStatus({
  usage,
  locale,
  accountLabel,
  accountBadge,
  normalText,
  abnormalText,
  viewDetailText,
  detailTitle,
  accountText,
  classPrefix,
}: DosageNotifyUsageStatusProps) {
  const [showDetail, setShowDetail] = useState(false);
  const { t } = useTranslation();
  if (usage.isNormal) {
    return <span className="quota-value high">{normalText}</span>;
  }

  const message = (locale.startsWith('zh') ? usage.dosageNotifyZh : usage.dosageNotifyEn)?.trim();
  const code = usage.dosageNotifyCode?.trim();
  const hasSeparateCode = code && code !== message;

  return (
    <>
      <span className={`${classPrefix}-usage-status`}>
        <span className="quota-value critical">{abnormalText}</span>
        <button
          type="button"
          className={`${classPrefix}-usage-detail-trigger`}
          onClick={() => setShowDetail(true)}
          title={viewDetailText}
        >
          {viewDetailText}
        </button>
      </span>
      {showDetail && (
        <DiagnosticDialog
          title={detailTitle}
          subjectLabel={accountText}
          subject={accountLabel}
          badge={accountBadge}
          copyText={[message, hasSeparateCode ? code : undefined].filter(Boolean).join('\n\n')}
          onClose={() => setShowDetail(false)}
        >
          <DiagnosticStatus title={abnormalText}>{message}</DiagnosticStatus>
          {hasSeparateCode && <DiagnosticText label={t('modals.errors.code')} text={code} />}
        </DiagnosticDialog>
      )}
    </>
  );
}
