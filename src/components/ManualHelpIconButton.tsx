import { BookOpen, HelpCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';

interface ManualHelpIconButtonProps {
  className: string;
  onClick?: () => void;
  iconSize?: number;
  book?: boolean;
}

function openManualPage() {
  window.dispatchEvent(new CustomEvent('app-request-navigate', { detail: 'manual' }));
}

export function ManualHelpIconButton({
  className,
  onClick,
  iconSize = 16,
  book = false,
}: ManualHelpIconButtonProps) {
  const { t } = useTranslation();
  const Icon = book ? BookOpen : HelpCircle;
  const manualTitle = t('manual.navTitle', '功能使用手册');

  return (
    <button
      type="button"
      className={className}
      onClick={onClick ?? openManualPage}
      title={manualTitle}
      aria-label={manualTitle}
    >
      <Icon size={iconSize} />
    </button>
  );
}
