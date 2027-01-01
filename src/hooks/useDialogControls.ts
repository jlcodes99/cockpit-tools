import { useRef } from 'react';
import { useEscCloseTopmost } from './useEscClose';
import { useModalFocusTrap } from './useModalFocusTrap';

/** One registration target for both focus and Escape, including stacked dialogs. */
export function useDialogControls(open: boolean, onClose: () => void, canEscape = true) {
  const ref = useRef<HTMLDivElement>(null);
  useModalFocusTrap(ref, open);
  useEscCloseTopmost(open && canEscape, onClose, ref);
  return { ref, tabIndex: -1, role: 'dialog', 'aria-modal': true } as const;
}
