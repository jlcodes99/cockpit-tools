type Rect = Pick<DOMRect, 'top' | 'bottom' | 'left' | 'width'>;

// Keep the highlighted control clickable. Constrain the bubble on the roomier
// side when long translations cannot fit either above or below the control.
export function placeGuide(rect: Rect, width: number, height: number, viewportWidth: number, viewportHeight: number) {
  const margin = 12;
  const gap = 14;
  const left = Math.max(margin, Math.min(rect.left + (rect.width - width) / 2, viewportWidth - width - margin));
  const above = rect.top - gap - margin;
  const below = viewportHeight - rect.bottom - gap - margin;
  const up = height > below && above > below;
  const maxHeight = Math.max(0, up ? above : below);
  const top = up ? rect.top - gap - Math.min(height, maxHeight) : rect.bottom + gap;
  return { left, top, maxHeight };
}
