import { useEffect, useRef, type RefObject } from 'react';

/**
 * Enter-to-confirm for secondary confirmation dialogs.
 *
 * Uses a LIFO stack so only the topmost open confirm receives Enter when dialogs nest.
 * Ignores IME composition, modifier combos, textarea/select/contenteditable input,
 * and controls with their own Enter action inside the current confirmation.
 */

type EnterConfirmEntry = {
  id: number;
  run: () => void;
  dialog?: RefObject<HTMLElement | null>;
  requireFocusWithinDialog: boolean;
};

const enterConfirmStack: EnterConfirmEntry[] = [];
let nextEnterConfirmId = 1;
let globalListenerAttached = false;

export function shouldIgnoreEnterTarget(target: EventTarget | null, dialog?: HTMLElement | null): boolean {
  if (!(target instanceof Element)) return false;
  if (target instanceof HTMLElement && target.isContentEditable) return true;

  const tag = target.tagName;
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true;

  // Multi-line rich text / custom editors often use role="textbox"
  if (target.getAttribute('role') === 'textbox' && target.getAttribute('aria-multiline') === 'true') {
    return true;
  }

  // Some account pages register the shortcut in their controller, without a DOM ref.
  // Let a focused Cancel / Close button handle Enter before the page-wide shortcut.
  const owner = dialog ?? target.closest('dialog[open], [aria-modal="true"], .modal, .modal-content');
  if (!owner) return false;
  const control = target.closest(
    'button, a[href], summary, input[type="button"], input[type="submit"], input[type="reset"], [role="button"], [role="link"]',
  );
  return control !== null && owner.contains(control);
}

function handleGlobalEnterKeyDown(event: KeyboardEvent) {
  if (event.key !== 'Enter') return;
  if (event.defaultPrevented) return;
  if (event.shiftKey || event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.isComposing || event.keyCode === 229) return;
  const top = enterConfirmStack[enterConfirmStack.length - 1];
  if (!top) return;
  const dialog = top.dialog?.current;
  if (top.requireFocusWithinDialog && !(event.target instanceof Element && dialog?.contains(event.target))) return;
  if (shouldIgnoreEnterTarget(event.target, dialog)) return;

  event.preventDefault();
  event.stopImmediatePropagation();
  top.run();
}

function ensureGlobalListener() {
  if (globalListenerAttached) return;
  window.addEventListener('keydown', handleGlobalEnterKeyDown, true);
  globalListenerAttached = true;
}

function teardownGlobalListenerIfIdle() {
  if (enterConfirmStack.length > 0 || !globalListenerAttached) return;
  window.removeEventListener('keydown', handleGlobalEnterKeyDown, true);
  globalListenerAttached = false;
}

export type UseEnterConfirmOptions = {
  /** Extra gate; when false the confirm is not registered even if isOpen is true. */
  enabled?: boolean;
  /** The active dialog whose focused controls can handle Enter themselves. */
  dialog?: RefObject<HTMLElement | null>;
  /** Let Enter outside this dialog reach the focused element or a higher dialog. */
  requireFocusWithinDialog?: boolean;
};

/**
 * When `isOpen` is true, pressing Enter triggers `onConfirm` (topmost dialog only).
 */
export function useEnterConfirm(
  isOpen: boolean,
  onConfirm: () => void,
  options?: UseEnterConfirmOptions,
) {
  const onConfirmRef = useRef(onConfirm);
  onConfirmRef.current = onConfirm;
  const enabled = options?.enabled !== false;
  const dialog = options?.dialog;
  const requireFocusWithinDialog = options?.requireFocusWithinDialog === true;

  useEffect(() => {
    if (!isOpen || !enabled) return;

    const entry: EnterConfirmEntry = {
      id: nextEnterConfirmId++,
      dialog,
      requireFocusWithinDialog,
      run: () => {
        onConfirmRef.current();
      },
    };
    enterConfirmStack.push(entry);
    ensureGlobalListener();

    return () => {
      const index = enterConfirmStack.findIndex((item) => item.id === entry.id);
      if (index >= 0) {
        enterConfirmStack.splice(index, 1);
      }
      teardownGlobalListenerIfIdle();
    };
  }, [isOpen, enabled, dialog, requireFocusWithinDialog]);
}
