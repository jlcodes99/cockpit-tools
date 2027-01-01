import type { CodexAccount } from '../types/codex';

// Restoring a running instance also starts diagnostics. Warn only for a
// recent switch that is still current when the delayed event arrives.
export function isRecentCodexSwitch(
  current: Pick<CodexAccount, 'id' | 'last_switched_at'> | null | undefined,
  accountId: string,
  now = Date.now(),
): boolean {
  if (!accountId || current?.id !== accountId || !current.last_switched_at) return false;
  const age = now - current.last_switched_at * 1000;
  return age >= 0 && age <= 120_000;
}
