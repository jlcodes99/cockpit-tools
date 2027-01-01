export type LogViewerMode = 'closed' | 'expanded' | 'minimized' | 'maximized';
export type FloatingMode = 'expanded' | 'minimized';
export const RESIZE_EDGES = ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw'] as const;
export type LogWindowHandle = 'move' | typeof RESIZE_EDGES[number];
export type LogWindowSize = { width: number; height: number };
export type LogWindowRect = LogWindowSize & { left: number; top: number };

const MINIMUM = {
  expanded: { width: 360, height: 248 },
  minimized: { width: 280, height: 120 },
};

function clamp(value: number, minimum: number, maximum: number) {
  return Math.min(maximum, Math.max(minimum, value));
}

/** Coordinates are relative to the room below the host title bar. */
export function logWindowRect(
  mode: Exclude<LogViewerMode, 'closed'>,
  space: LogWindowSize,
  preferred?: LogWindowRect,
): LogWindowRect {
  if (mode === 'maximized') return { ...space, left: 0, top: 0 };
  const initial = mode === 'minimized'
    ? { width: 448, height: 176 }
    : {
        width: clamp(Math.round(space.width * 0.52), 540, 760),
        height: clamp(Math.round(space.height * 0.5), 300, 460),
      };
  const width = clamp(preferred?.width ?? initial.width, MINIMUM[mode].width, space.width);
  const height = clamp(preferred?.height ?? initial.height, MINIMUM[mode].height, space.height);
  return {
    width,
    height,
    left: clamp(preferred?.left ?? space.width - width - 8, 0, space.width - width),
    top: clamp(preferred?.top ?? space.height - height - 8, 0, space.height - height),
  };
}

/** Move only the grabbed edges, even after the pointer passes the opposite edge. */
export function dragLogWindow(
  mode: FloatingMode, space: LogWindowSize, start: LogWindowRect,
  handle: LogWindowHandle, dx: number, dy: number,
): LogWindowRect {
  if (handle === 'move') {
    return logWindowRect(mode, space, { ...start, left: start.left + dx, top: start.top + dy });
  }
  let { left, top } = start;
  let right = left + start.width;
  let bottom = top + start.height;
  const minimum = MINIMUM[mode];
  if (handle.includes('w')) left = clamp(left + dx, 0, right - minimum.width);
  if (handle.includes('e')) right = clamp(right + dx, left + minimum.width, space.width);
  if (handle.includes('n')) top = clamp(top + dy, 0, bottom - minimum.height);
  if (handle.includes('s')) bottom = clamp(bottom + dy, top + minimum.height, space.height);
  return logWindowRect(mode, space, { left, top, width: right - left, height: bottom - top });
}
