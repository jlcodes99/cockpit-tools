import { useTranslation } from 'react-i18next';
import { DialogFrame } from '../DialogFrame';
import { ModalErrorMessage } from '../ModalErrorMessage';

interface Props {
  tag?: boolean;
  message: string;
  error: string | null;
  scrollKey: number;
  busy: boolean;
  onCancel: () => void;
  onDelete: () => void;
}

export function AccountRemovalDialog({ tag, message, error, scrollKey, busy, onCancel, onDelete }: Props) {
  const { t } = useTranslation();
  return (
    <div className="modal-overlay">
      <DialogFrame className="modal confirm-modal" title={t(tag ? 'common.confirmDeleteTag' : 'common.confirmDelete')}
        closeDisabled={busy} onClose={onCancel}>
        <div className="modal-body">
          <ModalErrorMessage message={error} scrollKey={scrollKey} />
          <p>{message}</p>
        </div>
        <div className="modal-footer">
          <button type="button" className="btn btn-secondary" onClick={onCancel} disabled={busy}>{t('common.cancel')}</button>
          <button type="button" className="btn btn-danger" onClick={onDelete} disabled={busy}>
            {busy ? t('common.processing') : t('common.delete')}
          </button>
        </div>
      </DialogFrame>
    </div>
  );
}
