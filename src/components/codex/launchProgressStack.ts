import type { SetStateAction } from 'react';

// A background launch may finish or fail while a different dialog is on top.
// Only a new instance opens another dialog. Existing events keep their position.
export function updateLaunchProgress<T extends { instanceId: string }>(
  entries: T[],
  update: SetStateAction<T | null>,
  instanceId?: string,
): T[] {
  const index = instanceId === undefined
    ? entries.length - 1
    : entries.findIndex((entry) => entry.instanceId === instanceId);
  const current = entries[index] ?? null;
  const next = typeof update === 'function' ? update(current) : update;
  if (current === next) return entries;
  if (!next) return entries.filter((_, i) => i !== index);
  if (index < 0) return [...entries, next];
  return entries.map((entry, i) => i === index ? next : entry);
}
