import type { CodexLocalAccessState, WorkbuddyCliCredits, WorkbuddyCliMember } from '../types/codexLocalAccess';

export type WorkbuddyCliMembers = ReadonlyMap<string, WorkbuddyCliMember>;

/** Only verified CLI logins can supply a balance to the service. */
export function workbuddyCliMembers(
  source: CodexLocalAccessState['workbuddyCli'],
  lookup: (id: string, seed?: WorkbuddyCliCredits | null) => WorkbuddyCliCredits | undefined,
): WorkbuddyCliMembers {
  const members = new Map<string, WorkbuddyCliMember>();
  if (!source) return members;
  const profiles = source.members ?? (source.memberId ? [{ ...source, memberId: source.memberId }] : []);
  for (const profile of profiles) {
    const { memberId } = profile;
    members.set(memberId, {
      memberId, inPool: profile.inPool, setupError: source.setupError ?? profile.setupError,
      credits: lookup(memberId, 'credits' in profile ? profile.credits : undefined),
    });
  }
  return members;
}

/** Queuing did not spend or invalidate the previous balance. A billing denial
 * does not by itself say whether model calls are authorized. */
export function currentWorkbuddyCliBalance(member: WorkbuddyCliMember): number | null {
  const credits = member.credits;
  if ((member.setupError && member.setupError !== 'cooldown') || !credits || credits.stale ||
      credits.updatedAt == null || !Number.isFinite(credits.updatedAt) || credits.updatedAt <= 0 ||
      (credits.error && credits.error !== 'queue_timeout')) return null;
  const left = credits.remaining;
  return left != null && Number.isFinite(left) && left >= 0 ? left : null;
}
