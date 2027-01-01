import { useId, type ComponentPropsWithoutRef, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { X } from 'lucide-react';
import { useDialogControls } from '../hooks/useDialogControls';
import { useModalScrollLock } from '../hooks/useModalScrollLock';

/** A dialog with a custom header still owns focus while it is open, including during a non-dismissible operation. */
export function DialogSurface({ onDismiss, ...props }: ComponentPropsWithoutRef<'div'> & { onDismiss?: () => void }) {
  const controls = useDialogControls(true, () => onDismiss?.(), !!onDismiss);
  useModalScrollLock(true);
  return <div {...controls} {...props} />;
}

/** Mount inside the overlay while the dialog is open. The caller owns its draft and close action. */
export function DialogFrame({ className, title, onClose, closeDisabled = false, children }: {
  className: string;
  title: ReactNode;
  onClose: () => void;
  closeDisabled?: boolean;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  return (
    <DialogSurface className={className} onDismiss={closeDisabled ? undefined : onClose}
      aria-labelledby={titleId} onClick={event => event.stopPropagation()}>
      <div className="modal-header">
        <h2 id={titleId}>{title}</h2>
        <button type="button" className="modal-close" aria-label={t('common.close')} disabled={closeDisabled} onClick={onClose}>
          <X size={18} />
        </button>
      </div>
      {children}
    </DialogSurface>
  );
}
