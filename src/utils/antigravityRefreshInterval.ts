const MAX_WAKEUP_REFRESH_MINUTES = 2;

/**
 * Keep the persisted platform interval compatible with the wakeup scheduler.
 * A one-minute interval is intentionally preserved for existing configurations.
 */
export function normalizeAntigravityRefreshMinutes(
  value: number,
  hasActiveResetWakeup: boolean,
): number {
  if (!hasActiveResetWakeup) return value;
  return value === -1 || value > MAX_WAKEUP_REFRESH_MINUTES
    ? MAX_WAKEUP_REFRESH_MINUTES
    : value;
}

export function isAntigravityRefreshOptionAllowed(
  value: string,
  hasActiveResetWakeup: boolean,
): boolean {
  if (!hasActiveResetWakeup) return true;
  const minutes = Number(value);
  return Number.isInteger(minutes) && minutes > 0 && minutes <= MAX_WAKEUP_REFRESH_MINUTES;
}
