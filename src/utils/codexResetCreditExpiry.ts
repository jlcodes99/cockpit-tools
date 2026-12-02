import type { CodexResetCredit, CodexResetCreditsSnapshot } from '../types/codex';

export const RESET_CREDIT_URGENT_SECONDS = 12 * 60 * 60;

function finitePositiveTimestamp(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : null;
}

function isSpendableResetCredit(credit: CodexResetCredit, now: number): boolean {
  const status = (credit.status || credit.raw_status || '').trim().toLowerCase();
  if (status !== 'available') return false;
  const expiresAt = finitePositiveTimestamp(credit.expires_at);
  return expiresAt === null || expiresAt > now;
}

/**
 * Order reset credits so available, unexpired cards appear first in the exact
 * consumption priority used by the backend: earliest finite expiry first,
 * non-expiring cards after finite ones, and ID ascending for ties.
 * Non-available or expired records stay after available cards in original order.
 */
export function sortResetCreditsForDisplay(
  credits: readonly CodexResetCredit[],
  now: number,
): CodexResetCredit[] {
  return credits
    .map((credit, index) => ({
      credit,
      index,
      spendable: isSpendableResetCredit(credit, now),
      expiresAt: finitePositiveTimestamp(credit.expires_at),
    }))
    .sort((a, b) => {
      if (a.spendable !== b.spendable) return a.spendable ? -1 : 1;
      if (!a.spendable) return a.index - b.index;
      if (a.expiresAt !== b.expiresAt) {
        if (a.expiresAt === null) return 1;
        if (b.expiresAt === null) return -1;
        return a.expiresAt - b.expiresAt;
      }
      const idA = a.credit.id ?? '';
      const idB = b.credit.id ?? '';
      if (idA !== idB) return idA < idB ? -1 : 1;
      return a.index - b.index;
    })
    .map(entry => entry.credit);
}

/** Prefer individual unconsumed credits; the summary may become stale over time. */
export function getResetCreditExpiry(snapshot: CodexResetCreditsSnapshot, now: number) {
  if (snapshot.available_count === 0) return null;
  const candidates = snapshot.credits
    .filter(credit => !['redeemed', 'used', 'consumed', 'expired'].includes(
      (credit.status || credit.raw_status || 'available').trim().toLowerCase(),
    ))
    .map(credit => credit.expires_at)
    .filter((value): value is number => typeof value === 'number' && Number.isFinite(value) && value > 0);
  const future = candidates.filter(value => value > now);
  const summary = snapshot.next_expires_at;
  const expiresAt = future.length ? Math.min(...future)
    : candidates.length ? Math.max(...candidates)
    : typeof summary === 'number' && Number.isFinite(summary) && summary > 0 ? summary : null;
  if (expiresAt === null) return null;
  const remaining = expiresAt - now;
  return { expiresAt, remaining, expired: remaining <= 0,
    urgent: remaining > 0 && remaining < RESET_CREDIT_URGENT_SECONDS };
}
