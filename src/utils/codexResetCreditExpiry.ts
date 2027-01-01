import type { CodexQuota, CodexResetCredit, CodexResetCreditsSnapshot } from '../types/codex';

export const RESET_CREDIT_URGENT_SECONDS = 12 * 60 * 60;

function creditStatus(credit: CodexResetCredit) {
  return (credit.status?.trim() || credit.raw_status?.trim() || '').toLowerCase();
}

export function resetCreditState(credit: CodexResetCredit, now = Math.floor(Date.now() / 1000)) {
  const status = creditStatus(credit);
  if (credit.redeemed_at != null || ['used', 'redeemed', 'consumed'].includes(status)) return 'redeemed';
  if (status === 'expired' || (credit.expires_at != null && credit.expires_at <= now)) return 'expired';
  return !status || status === 'available' ? 'available' : 'unknown';
}

export function isAvailableResetCredit(credit: CodexResetCredit) {
  return resetCreditState(credit) === 'available';
}

export function resetCreditCount(
  quota?: Pick<CodexQuota, 'reset_credits_available' | 'reset_credits' | 'reset_credits_next_expires_at'>,
  now = Math.floor(Date.now() / 1000),
) {
  const value = quota?.reset_credits_available;
  const reported = typeof value === 'number' && Number.isFinite(value) ? value : null;
  if (reported != null && reported <= 0) return 0;
  const credits = quota?.reset_credits;
  if (!credits?.length) {
    if (reported === 1 && quota?.reset_credits_next_expires_at != null && quota.reset_credits_next_expires_at <= now) return 0;
    return reported;
  }
  const count = credits.filter(credit => resetCreditState(credit, now) === 'available').length;
  // The snapshot's first available expiry excludes rows already elapsed when
  // the server total was read. Only later expirations can reduce that total.
  const firstExpiry = quota?.reset_credits_next_expires_at;
  const expiredLocally = credits.filter((credit) => {
    const status = creditStatus(credit);
    return credit.redeemed_at == null
      && (!status || status === 'available')
      && credit.expires_at != null
      && (firstExpiry == null || credit.expires_at >= firstExpiry)
      && credit.expires_at <= now;
  }).length;
  // Preserve an explicit upstream total for subsets minus locally expired cards,
  // while never inflating above a server-reported count below local credits.
  if (reported != null) {
    if (!count && firstExpiry == null) return 0;
    if (reported <= count) return reported;
    return Math.max(count, reported - expiredLocally);
  }
  return count;
}

/** Prefer individual unconsumed credits; the summary may become stale over time. */
export function getResetCreditExpiry(snapshot: CodexResetCreditsSnapshot, now: number) {
  if (snapshot.available_count === 0) return null;
  const candidates = snapshot.credits
    .filter(credit => resetCreditState(credit, Number.NEGATIVE_INFINITY) === 'available')
    .map(credit => credit.expires_at)
    .filter((value): value is number => typeof value === 'number' && Number.isFinite(value) && value > 0);
  const future = candidates.filter(value => value > now);
  const summary = snapshot.next_expires_at;
  const expiresAt = future.length ? Math.min(...future)
    : candidates.length ? Math.max(...candidates)
    : !snapshot.credits.length && typeof summary === 'number' && Number.isFinite(summary) && summary > 0 ? summary : null;
  if (expiresAt === null) return null;
  const remaining = expiresAt - now;
  return { expiresAt, remaining, expired: remaining <= 0,
    urgent: remaining > 0 && remaining < RESET_CREDIT_URGENT_SECONDS };
}
