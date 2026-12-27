import { Check, Copy } from 'lucide-react';
import { useTranslation } from 'react-i18next';

interface Props {
  item: 'link' | 'code';
  copied: boolean;
  onCopy: () => void;
}

export function OAuthCopyButton({ item, copied, onCopy }: Props) {
  const { t } = useTranslation();
  const label = item === 'link' ? t('common.shared.oauth.copyAuthLink') : t('common.shared.oauth.copyDeviceCode');
  return (
    <button
      type="button"
      className="btn btn-secondary oauth-copy-button"
      title={copied ? t('common.copied') : label}
      aria-label={label}
      onClick={onCopy}
    >
      {copied ? <Check size={16} /> : <Copy size={16} />}
    </button>
  );
}
