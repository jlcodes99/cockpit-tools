export const DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES = 10;
// Stored by the scheduler as an i32 number of minutes.
export const MAX_QUOTA_RESET_COOLDOWN_MINUTES = 2147483647;

export function isValidQuotaResetCooldownMinutes(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value)
    && value >= DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES
    && value <= MAX_QUOTA_RESET_COOLDOWN_MINUTES;
}

export function normalizeQuotaResetCooldownMinutes(value: unknown): number {
  return isValidQuotaResetCooldownMinutes(value) ? value : DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES;
}
