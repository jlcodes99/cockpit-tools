import type { KeyboardEvent } from 'react';

/** Move focus only. Enter and Space still use each control's native activation. */
export function moveMenuFocus(event: KeyboardEvent<HTMLElement>, selector: string, axis: 'vertical' | 'horizontal' = 'vertical') {
  const prevKey = axis === 'horizontal' ? 'ArrowLeft' : 'ArrowUp';
  const nextKey = axis === 'horizontal' ? 'ArrowRight' : 'ArrowDown';
  if (![nextKey, prevKey, 'Home', 'End'].includes(event.key)
    || event.altKey || event.ctrlKey || event.metaKey || event.nativeEvent.isComposing) return;

  const items = Array.from(event.currentTarget.querySelectorAll<HTMLElement>(selector));
  if (!items.length) return;
  const current = items.findIndex(item => item === document.activeElement);
  let next: number;
  if (event.key === 'Home') next = 0;
  else if (event.key === 'End') next = items.length - 1;
  else if (event.key === prevKey) next = current <= 0 ? items.length - 1 : current - 1;
  else next = (current + 1) % items.length;
  event.preventDefault();
  items[next].focus();
}
