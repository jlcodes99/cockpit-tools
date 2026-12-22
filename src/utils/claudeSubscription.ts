import type { ClaudeAccount } from '../types/claude';

export type ClaudeSubscriptionState =
  | 'active'
  | 'ending'
  | 'ended'
  | 'paused'
  | 'payment_failed'
  | 'other';

export interface ClaudeSubscription {
  state: ClaudeSubscriptionState;
  /** Status exactly as Claude reported it. */
  status: string;
  /** Next charge, end of plan, end of pause or end of access, depending on `state`. */
  date: Date | null;
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function readDate(value: unknown): Date | null {
  if (typeof value === 'number' && value > 0) {
    return new Date(value > 10_000_000_000 ? value : value * 1000);
  }
  if (typeof value !== 'string' || !value.trim()) return null;
  const text = value.trim();
  // A bare date is a calendar day. Parsing it as UTC shows the day before in the Americas.
  const date = new Date(/^\d{4}-\d{2}-\d{2}$/.test(text) ? `${text}T00:00:00` : text);
  return Number.isNaN(date.getTime()) ? null : date;
}

/** Reads the subscription saved by the last successful refresh of a Claude Desktop account. */
export function getClaudeSubscription(
  account: Pick<ClaudeAccount, 'claude_usage_raw' | 'quota_error'>,
  now = Date.now(),
): ClaudeSubscription | null {
  // After a failed refresh the saved status may no longer be true.
  if (account.quota_error) return null;
  const details = asRecord(
    asRecord(asRecord(account.claude_usage_raw)?.endpoints)?.subscriptionDetails,
  );
  const status = typeof details?.status === 'string' ? details.status.trim() : '';
  if (!details || !status) return null;

  const endsAt = readDate(details.plan_ending_at);
  if (['canceled', 'cancelled', 'expired'].includes(status) || (endsAt && endsAt.getTime() <= now)) {
    return { state: 'ended', status, date: endsAt };
  }
  if (['past_due', 'unpaid'].includes(status)) {
    return { state: 'payment_failed', status, date: readDate(details.past_due_access_until) };
  }
  const pausedUntil = readDate(details.payment_paused_until);
  if (status === 'paused' || (pausedUntil && pausedUntil.getTime() > now)) {
    return { state: 'paused', status, date: pausedUntil };
  }
  if (endsAt) return { state: 'ending', status, date: endsAt };
  return {
    state: status === 'active' ? 'active' : 'other',
    status,
    date: readDate(details.next_charge_at) ?? readDate(details.next_charge_date),
  };
}
