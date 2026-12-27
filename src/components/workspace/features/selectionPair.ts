/** One checked row compares against the confirmed current identity. Two checked rows always win. */
export function selectionPair<T extends { id: string }>(
  rows: readonly T[], checked: readonly string[] | ReadonlySet<string>, currentId?: string | null,
): readonly [T, T] | null {
  const size = 'size' in checked ? checked.size : checked.length;
  if (size !== 1 && size !== 2) return null;
  const ids = Array.from(checked);
  const firstId = size === 1 ? currentId : ids[0];
  const secondId = ids[size - 1];
  if (!firstId || !secondId || firstId === secondId) return null;
  const first = rows.find(item => item.id === firstId);
  const second = rows.find(item => item.id === secondId);
  return first && second ? [first, second] : null;
}
