import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { scrollElementIntoView } from '../utils/reducedMotion';

/** Field validation stays beside the field; backend failures use the modal's fixed error area. */
export function useDialogFieldValidation<Field extends string>(draft: unknown, open: boolean) {
  const id = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const frame = useRef<number | undefined>(undefined);
  const [error, setError] = useState<{ field: Field; message: string } | null>(null);
  useEffect(() => {
    setError(null);
    return () => { if (frame.current !== undefined) window.cancelAnimationFrame(frame.current); };
  }, [draft, open]);
  const report = useCallback((field: Field, message: string) => {
    setError({ field, message });
    if (frame.current !== undefined) window.cancelAnimationFrame(frame.current);
    frame.current = window.requestAnimationFrame(() => {
      const group = dialog.current?.querySelector<HTMLElement>(`[data-dialog-field="${field}"]`);
      if (!group) return;
      scrollElementIntoView(group, { block: group.clientHeight > (dialog.current?.clientHeight ?? 0) / 2 ? 'start' : 'nearest' });
      (group.querySelector<HTMLElement>('input:not(:disabled):not([type=hidden]), textarea:not(:disabled), button:not(:disabled), select:not(:disabled)') ?? group).focus({ preventScroll: true });
    });
  }, []);
  const clear = useCallback(() => {
    setError(null);
    if (frame.current !== undefined) window.cancelAnimationFrame(frame.current);
  }, []);
  const description = (field: Field) => error?.field === field ? `${id}-${field}-error` : undefined;
  const message = (field: Field) => error?.field === field
    ? <p id={description(field)} className="dialog-field-error" role="alert">{error.message}</p>
    : null;
  return { dialog, report, clear, message, description, invalid: (field: Field) => error?.field === field };
}
