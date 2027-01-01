import { containsWithScrollbar } from '../utils/scrollbarContainment';
import { useEffect, type RefObject } from 'react';
import { registerModal, topModal, unregisterModal } from './modalStack';

function topFocusTrap(exclude?: HTMLElement | null, closingNode?: HTMLElement | null) {
  return topModal(window, { focusOnly: true, exclude, closingNode });
}

// Hidden file inputs, collapsed panels and arrow-key-only options cannot end a Tab cycle.
function edgeControl(dialog: HTMLElement, last: boolean) {
  const controls = dialog.querySelectorAll<HTMLElement>(
    'button, a[href], input, select, textarea, summary, [tabindex], [contenteditable="true"]',
  );
  for (let i = last ? controls.length - 1 : 0; i >= 0 && i < controls.length; i += last ? -1 : 1) {
    const el = controls[i];
    if (el.tabIndex < 0 || el.matches(':disabled') || el.closest('[inert]') || !el.getClientRects().length) continue;
    if (getComputedStyle(el).visibility === 'visible') return el;
  }
  return null;
}

/**
 * Keep Tab inside an open dialog and restore the previous focus on close.
 * ESC handling and overlay behaviour stay with each dialog's own markup.
 */
export function useModalFocusTrap(
  dialog: RefObject<HTMLElement | null>,
  open: boolean,
  restoreFocus = true,
  active = true,
): void {
  useEffect(() => {
    if (!open) return;
    const node = dialog.current;
    const previous = document.activeElement;
    return () => {
      const remaining = topFocusTrap(node);
      // React clears refs and detaches nodes before effect cleanup. Retain this node
      // for its own closing priority, while ignoring other detached registry entries.
      const closingWasTop = topFocusTrap(undefined, node)?.node() === node;
      if (restoreFocus && previous instanceof HTMLElement && previous.isConnected
        && (!remaining || containsWithScrollbar(remaining.node(), previous))) previous.focus();
      else if (restoreFocus && closingWasTop && remaining) remaining.node()?.focus();
    };
  }, [dialog, open, restoreFocus]);

  // Suspension must keep the original return target when a child dialog opens.
  useEffect(() => {
    if (!open || !active) return;
    const node = dialog.current;
    if (!node) return;
    const entry = registerModal({ node: () => node, focus: true });
    if (topFocusTrap() === entry && !containsWithScrollbar(node, document.activeElement)) node.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Tab' || topFocusTrap() !== entry) return;
      const from = edgeControl(node, !event.shiftKey);
      if (!from || document.activeElement === from || document.activeElement === node) {
        event.preventDefault();
        (edgeControl(node, event.shiftKey) ?? node).focus();
      }
    };
    // Clicking a backdrop can move focus to body in WebKit. Recover the next Tab
    // before browser navigation reaches background controls, without intercepting
    // focus/keys in portaled menus or another registered dialog.
    const onDocumentKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Tab' || topFocusTrap() !== entry) return;
      const focused = document.activeElement;
      if (focused && focused !== document.body && focused !== document.documentElement) return;
      event.preventDefault();
      (edgeControl(node, event.shiftKey) ?? node).focus();
    };
    node.addEventListener('keydown', onKeyDown);
    document.addEventListener('keydown', onDocumentKeyDown, true);
    return () => {
      document.removeEventListener('keydown', onDocumentKeyDown, true);
      node.removeEventListener('keydown', onKeyDown);
      unregisterModal(entry);
    };
  }, [dialog, open, active]);
}
