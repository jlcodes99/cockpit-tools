export const FLOATING_CARD_OPACITY_OPTIONS = [1, 0.85, 0.7, 0.55, 0.4, 0.25, 0] as const;
export const FLOATING_CARD_WIDTH = 250;

export function normalizeFloatingCardOpacity(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : 1;
}

export function nextFloatingCardOpacity(value: number): number {
  const current = normalizeFloatingCardOpacity(value);
  return FLOATING_CARD_OPACITY_OPTIONS.find((option) => option < current - 0.001) ?? 1;
}

export function floatingCardTargetHeight(minimal: boolean, contentHeight: number, confirmOpen: boolean): number {
  const minimum = confirmOpen ? (minimal ? 240 : 290) : 0;
  return Math.max(minimum, Math.min(520, Math.ceil(contentHeight)));
}

export function floatingCardResizeHeight(
  minimal: boolean,
  contentHeight: number,
  confirmOpen: boolean,
  viewport: Pick<Window, 'innerWidth' | 'innerHeight'>,
): number | null {
  if (!Number.isFinite(contentHeight) || contentHeight <= 0) return null;
  if (viewport.innerWidth <= 0 || viewport.innerHeight <= 0) return null;
  // The non-resizable native window is always 250 logical pixels wide.
  // WebView zoom changes CSS pixels, including both measured heights.
  const scale = FLOATING_CARD_WIDTH / viewport.innerWidth;
  const target = floatingCardTargetHeight(minimal, contentHeight * scale, confirmOpen);
  return Math.abs(target - viewport.innerHeight * scale) <= 2 ? null : target;
}

export function measureFloatingCardContentHeight(shell: HTMLElement): number {
  const originalHeight = shell.style.getPropertyValue('height');
  const priority = shell.style.getPropertyPriority('height');
  // The visible shell fills the viewport. Measure its natural layout before
  // requesting a new window size so an oversized viewport can shrink again.
  shell.style.setProperty('height', 'auto');
  try {
    return shell.getBoundingClientRect().height;
  } finally {
    if (originalHeight) shell.style.setProperty('height', originalHeight, priority);
    else shell.style.removeProperty('height');
  }
}
