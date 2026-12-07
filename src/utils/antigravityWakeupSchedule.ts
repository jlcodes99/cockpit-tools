export function calculateNextIntervalRuns(
  startMinutes: number,
  endMinutes: number,
  intervalHours: number,
  count: number,
  now: Date,
): Date[] {
  const runs = new Set<number>();
  const intervalMs = Math.max(1, intervalHours) * 60 * 60 * 1000;
  const crossesMidnight = startMinutes > endMinutes;
  const firstDayOffset = crossesMidnight ? -1 : 0;
  const after = now.getTime();
  const localTime = (dayOffset: number, minutes: number) => new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + dayOffset,
    Math.floor(minutes / 60),
    minutes % 60,
  ).getTime();

  for (let dayOffset = firstDayOffset; dayOffset < 7; dayOffset += 1) {
    const windowStart = localTime(dayOffset, startMinutes);
    const windowEnd = localTime(dayOffset + (crossesMidnight ? 1 : 0), endMinutes);
    for (let candidate = windowStart; candidate <= windowEnd; candidate += intervalMs) {
      if (candidate > after) {
        runs.add(candidate);
      }
    }
  }
  return [...runs].sort((a, b) => a - b).slice(0, count).map(run => new Date(run));
}
