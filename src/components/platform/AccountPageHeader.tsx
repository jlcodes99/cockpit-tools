import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { ManualHelpIconButton } from '../ManualHelpIconButton';
import { useModernAccounts } from './AccountAppearance';

interface Props {
  children: ReactNode;
  onOpenManual?: () => void;
  version?: ReactNode;
  navigationClass?: string;
}

export function AccountPageHeader({ children, version, onOpenManual, navigationClass = '' }: Props) {
  const { t } = useTranslation();
  const modern = useModernAccounts();
  const content = (
    <>
      <div className="page-top-strip">
        <div className="page-top-strip-left">
          <span className="page-top-strip-label">{t('settings.general.accountManagement', 'Account')}</span>
          <ManualHelpIconButton book className="platform-header-help" onClick={onOpenManual} />
        </div>
        {version ? <div className="page-top-strip-right">{version}</div>
          : <div className="page-top-strip-right-placeholder" aria-hidden="true" />}
      </div>
      <div className={`page-tabs-row page-tabs-center page-tabs-row-with-leading ${navigationClass}`.trim()}>
        {children}
      </div>
    </>
  );
  return modern ? <header className="account-page-header">{content}</header> : content;
}
