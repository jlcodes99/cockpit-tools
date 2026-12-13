import { useId, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../hooks/useModalScrollLock';
import './SettingsStorageOverviewSection.css';

interface SettingsStorageDialogProps {
  title: string;
  onClose: () => void;
  children: ReactNode;
  actions: ReactNode;
  notice?: ReactNode;
}

export function SettingsStorageDialog({
  title, onClose, children, actions, notice,
}: SettingsStorageDialogProps) {
  const { t } = useTranslation();
  const dialog = useRef<HTMLDivElement>(null);
  const titleId = useId();
  useEscCloseTopmost(true, onClose, dialog);
  useModalFocusTrap(dialog, true);
  useModalScrollLock(true);

  return createPortal(
    <div className="modal-overlay storage-management-overlay">
      <div ref={dialog} className="modal storage-management-dialog" role="dialog" aria-modal="true"
        aria-labelledby={titleId} tabIndex={-1}>
        <header className="modal-header">
          <h2 id={titleId}>{title}</h2>
          <button type="button" className="modal-close" onClick={onClose} aria-label={t('common.close')}>
            <X aria-hidden="true" />
          </button>
        </header>
        {notice}
        <div className="modal-body">{children}</div>
        <footer className="modal-footer">
          <div className="storage-management-actions">{actions}</div>
        </footer>
      </div>
    </div>,
    document.body,
  );
}
