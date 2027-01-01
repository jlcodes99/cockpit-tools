import { RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { parseFileCorruptedError } from './FileCorruptedModal';

export function AccountListError({ error, retry }: {
  error?: string | null;
  retry: () => Promise<void>;
}) {
  const { t } = useTranslation();
  if (!error) return null;
  const file = parseFileCorruptedError(error);
  const detail = file
    ? t('error.fileCorrupted.description', { fileName: file.file_name })
    : error.replace(/^Error:\s*/, '').trim();
  return (
    <div className="action-message error account-list-error" role="alert">
      <div className="account-list-error-detail">
        <strong>{t('common.shared.accountListFailed')}</strong>
        {detail && <span title={detail}>{detail}</span>}
      </div>
      <button type="button" className="btn btn-secondary btn-sm" onClick={() => void retry()}>
        <RefreshCw size={14} aria-hidden="true" />
        {t('common.retry')}
      </button>
    </div>
  );
}
