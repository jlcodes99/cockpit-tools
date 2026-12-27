import { useEffect, useLayoutEffect, useRef, type ReactNode, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { containsWithScrollbar } from '../../utils/scrollbarContainment';

interface PopupProps {
  id: string;
  label: string;
  trigger: RefObject<HTMLButtonElement | null>;
  mode: 'menu' | 'edit' | null;
  close: (restore: boolean) => void;
  children: ReactNode;
}

export function QuickActionPopup({ id, label, trigger, mode, close, children }: PopupProps) {
  const panel = useRef<HTMLDivElement>(null);
  useEscCloseTopmost(!!mode, () => close(true), panel);
  useLayoutEffect(() => {
    const root = panel.current;
    const anchor = trigger.current;
    if (!mode || !root || !anchor) return;
    root.dir = getComputedStyle(anchor).direction;
    const place = () => {
      const rect = anchor.getBoundingClientRect();
      if (rect.bottom <= 0 || rect.top >= window.innerHeight || !rect.width) {
        close(false);
        return;
      }
      const margin = 10;
      const gap = 6;
      const above = rect.top - margin - gap;
      const below = window.innerHeight - rect.bottom - margin - gap;
      const up = below < root.scrollHeight && above > below;
      const left = root.dir === 'rtl' ? rect.left : rect.right - root.offsetWidth;
      root.style.left = Math.max(margin, Math.min(left, window.innerWidth - root.offsetWidth - margin)) + 'px';
      root.style.top = up ? 'auto' : rect.bottom + gap + 'px';
      root.style.bottom = up ? window.innerHeight - rect.top + gap + 'px' : 'auto';
      root.style.maxHeight = Math.max(0, up ? above : below) + 'px';
    };
    place();
    // A delayed scroll event can arrive just after a card is brought into view.
    // Reposition on ancestor scroll, without closing the menu on that same click.
    const follow = (event: Event) => {
      if (event.target instanceof Node && event.target.contains(anchor)) place();
    };
    const first = root.querySelector<HTMLElement>('button:not(:disabled)');
    (first && !first.matches('.danger, .btn-danger, .is-danger, [data-danger]') ? first : root)
      .focus({ preventScroll: true });
    const observer = new ResizeObserver(place);
    observer.observe(root);
    if (anchor.parentElement) observer.observe(anchor.parentElement);
    document.addEventListener('scroll', follow, true);
    window.addEventListener('resize', place);
    return () => {
      observer.disconnect();
      document.removeEventListener('scroll', follow, true);
      window.removeEventListener('resize', place);
    };
  }, [mode, trigger, close]);

  useEffect(() => {
    if (!mode) return;
    const outside = (event: Event) => {
      if (event.target instanceof Node && (containsWithScrollbar(panel.current, event.target) ||
        trigger.current?.contains(event.target))) return;
      close(false);
    };
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('focusin', outside);
    return () => {
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('focusin', outside);
    };
  }, [mode, close, trigger]);

  return createPortal(
    <div id={id} tabIndex={-1} role="group" aria-label={label} className="quick-popup" ref={panel}
      data-mode={mode} hidden={!mode}
      onKeyDown={event => {
        if (event.key !== 'Tab') return;
        const controls = Array.from(event.currentTarget.querySelectorAll<HTMLElement>(
          'button:not(:disabled),input:not(:disabled)',
        )).filter(control => control.tabIndex >= 0 && !control.closest('[hidden]'));
        const edge = event.shiftKey ? controls[0] : controls[controls.length - 1];
        if (event.target === edge || (event.shiftKey && event.target === event.currentTarget)) {
          event.preventDefault();
          close(true);
        }
      }}
      onClick={event => event.stopPropagation()} onPointerDown={event => event.stopPropagation()}>
      {children}
    </div>, document.body,
  );
}
