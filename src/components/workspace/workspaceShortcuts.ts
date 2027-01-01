import type { KeyboardEvent as ReactKeyboardEvent } from 'react';
import { isPlatformRuntimeSupported } from '../../utils/platformRuntimeSupport';

const mac = isPlatformRuntimeSupported('macos-only');
export const jumpShortcut = mac ? '⌘ K' : 'Ctrl K';
export const searchShortcut = mac ? '⌘ F' : 'Ctrl F';
export const jumpKeys = mac ? 'Meta+k' : 'Control+k';
export const searchKeys = mac ? 'Meta+f' : 'Control+f';

export function handleWorkspaceShortcut(event: KeyboardEvent, showJump: () => void) {
  if (event.defaultPrevented || event.isComposing || event.repeat || event.shiftKey || event.altKey
    || !(event.ctrlKey || event.metaKey)) return;
  const key = event.key.toLowerCase();
  if (key !== 'k' && key !== 'f') return;
  // Leave focus, native find and shortcuts to the topmost dialog when one is open.
  const dialogs = document.querySelectorAll('dialog[open], [aria-modal="true"], .modal-overlay, .dialog-overlay');
  if ([...dialogs].some(dialog => dialog.getClientRects().length)) return;
  if (key === 'k') {
    event.preventDefault();
    showJump();
    return;
  }
  const fields = document.querySelectorAll<HTMLInputElement | HTMLButtonElement>(
    '.workspace-shell .main-wrapper :is(.workspace-search, .account-overview-toolbar .search-box) input:not(:disabled),'
    + '.workspace-shell .main-wrapper :is(.codex-session-search-field, .manual-search, .codex-proxy-search, .search-box) input:not(:disabled),'
    + '.workspace-shell .main-wrapper input[type="search"]:not(:disabled),'
    + '.workspace-shell .workspace-settings-find',
  );
  const active = [...fields].find(input => input.getClientRects().length);
  if (!active) return;
  event.preventDefault();
  if ('select' in active) {
    active.focus();
    active.select();
  } else {
    active.click();
  }
}

export function focusWorkspaceTab(event: ReactKeyboardEvent<HTMLElement>) {
  if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey
    || event.nativeEvent.isComposing || !['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
  const targets = [...event.currentTarget.querySelectorAll<HTMLButtonElement>(
    '.page-tabs > .filter-tab:not(:disabled), .page-more-trigger:not(:disabled), .workspace-platform-tab:not(:disabled),'
    + ' .workspace-settings-sections > [data-section]:not(:disabled)',
  )];
  const active = targets.findIndex(target => target === event.target);
  if (active < 0) return;
  event.preventDefault();
  const rtl = getComputedStyle(event.currentTarget).direction === 'rtl';
  const step = (event.key === 'ArrowRight') !== rtl ? 1 : -1;
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? targets.length - 1
    : (active + step + targets.length) % targets.length;
  targets[next].focus();
}
