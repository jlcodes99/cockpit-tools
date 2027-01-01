import { useTranslation } from 'react-i18next';
import { useState } from 'react';
import { Eye, EyeOff } from 'lucide-react';

export function SecretValue({ value }: { value: string }) {
  const { t } = useTranslation();
  const [visible, setVisible] = useState(false);
  const label = [t(visible ? 'common.hide' : 'common.show'), t('twoFactorAuth.tableSecret')].join(' ');
  return (
    <>
      <span className="tfa-secret-value" dir="ltr" title={visible ? value : undefined}>
        {visible ? value : '•••• ••••'}
      </span>
      <button className="action-btn workspace-secret-visibility" type="button"
        aria-label={label} title={label} aria-pressed={visible} onClick={() => setVisible(previous => !previous)}>
        {visible ? <EyeOff size={15} /> : <Eye size={15} />}
      </button>
    </>
  );
}
