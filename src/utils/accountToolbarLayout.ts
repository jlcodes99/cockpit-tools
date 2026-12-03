export function countVisibleAccountActions(
  availableWidth: number,
  fixedWidths: number[],
  actionWidths: number[],
  moreWidth: number,
  gap: number,
): number {
  // The essential controls can wrap. Optional actions use the space on the
  // final row, including a new row if More by itself would have to wrap.
  let fixedWidth = 0;
  for (const width of fixedWidths) {
    const alongside = fixedWidth + gap + width;
    fixedWidth = fixedWidth > 0 && alongside <= availableWidth ? alongside : width;
  }
  const availableAfterFixed = fixedWidth > 0 ? availableWidth - fixedWidth - gap : availableWidth;
  const actionSpace = availableAfterFixed < moreWidth ? availableWidth : availableAfterFixed;
  const allActionsWidth = actionWidths.reduce((sum, width) => sum + width + gap, -gap);
  if (allActionsWidth <= actionSpace) return actionWidths.length;

  let usedWidth = moreWidth;
  for (const [index, width] of actionWidths.entries()) {
    usedWidth += width + gap;
    if (usedWidth > actionSpace) return index;
  }
  return actionWidths.length;
}
