// Identifiers belong to a feature, never an account, label, key or array position.
export interface ActionLayout {
  pinned: string[];
  hidden: string[];
  autoFill: boolean;
}

export const defaultLayout: ActionLayout = { pinned: [], hidden: [], autoFill: true };
export type Placement = 'pin' | 'auto' | 'more';

export function readLayout(value: string | null): ActionLayout {
  if (!value) return defaultLayout;
  try {
    const { pinned, hidden, autoFill } = JSON.parse(value);
    const ids = (items: unknown) => Array.isArray(items) &&
      items.every(item => typeof item === 'string' && /^[a-zA-Z0-9_-]+$/.test(item));
    if (ids(pinned) && ids(hidden) && typeof autoFill === 'boolean') {
      return { pinned: [...new Set<string>(pinned)], hidden: [...new Set<string>(hidden)], autoFill };
    }
  } catch { /* An unreadable preference must not remove the actions. */ }
  return defaultLayout;
}

export function placeAction(layout: ActionLayout, id: string, placement: Placement): ActionLayout {
  const pinned = layout.pinned.filter(item => item !== id);
  const hidden = layout.hidden.filter(item => item !== id);
  if (placement === 'pin') pinned.push(id);
  if (placement === 'more') hidden.push(id);
  return { ...layout, pinned, hidden };
}

// A temporarily unavailable command (another account type, a busy task, etc.)
// keeps its slot when the currently available pins change order.
export function reorderPins(layout: ActionLayout, visible: string[], from: string, to: string): ActionLayout {
  const sorted = layout.pinned.filter(id => visible.includes(id));
  const start = sorted.indexOf(from);
  const end = sorted.indexOf(to);
  if (start < 0 || end < 0 || start === end) return layout;
  sorted.splice(start, 1);
  sorted.splice(end, 0, from);
  let next = 0;
  return { ...layout, pinned: layout.pinned.map(id => visible.includes(id) ? sorted[next++] : id) };
}

export interface ActionSpec {
  id: string;
  manual?: boolean;
}

export function placementOf(layout: ActionLayout, item: ActionSpec): Placement {
  if (layout.pinned.includes(item.id)) return 'pin';
  if (layout.hidden.includes(item.id) || item.manual) return 'more';
  return 'auto';
}

export function orderedActions<T extends ActionSpec>(
  items: T[], layout: ActionLayout, priority: readonly string[] = [],
): T[] {
  const rank = (item: T) => {
    const pin = layout.pinned.indexOf(item.id);
    if (pin >= 0) return pin;
    const index = priority.indexOf(item.id);
    return layout.pinned.length + (index < 0 ? priority.length : index);
  };
  return [...items].sort((a, b) => rank(a) - rank(b));
}

// The trigger is always available, including when all commands fit.
// Widths and gap are in the same CSS pixels as the strip's content box.
export function fitActions(
  ordered: ActionSpec[], layout: ActionLayout, widths: ReadonlyMap<string, number>,
  space: number, trigger: number, gap: number,
): string[] {
  let left = space - trigger;
  const shown: string[] = [];
  for (const item of ordered) {
    const placement = placementOf(layout, item);
    if (placement === 'more' || (placement === 'auto' && !layout.autoFill)) continue;
    const width = widths.get(item.id);
    if (!width || width + gap > left) continue;
    shown.push(item.id);
    left -= width + gap;
  }
  return shown;
}
