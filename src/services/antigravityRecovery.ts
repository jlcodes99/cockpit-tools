import { parseWakeupStructuredError } from '../utils/wakeupRuntimeError';
import { create } from 'zustand';
import { agyRenewalDetail } from '../utils/antigravityCliError';
import { AntigravityPostSwitchLaunchError } from '../utils/antigravitySwitchError';

export function recoveryKind(error: unknown) {
  if (error instanceof AntigravityPostSwitchLaunchError) return;
  const raw = String(error).replace(/^Error:\s*/, '').replace(/^Account error:\s*/, '').trim();
  if (parseWakeupStructuredError(raw)?.kind === 'auth_required') return 'login';
  const detail = agyRenewalDetail(raw);
  const code = detail ? raw.split('\n', 1)[0] : raw;
  if (/^(invalid_grant|invalid_token|ANTIGRAVITY_UNIFIED_LOGIN_(REQUIRED|UNAVAILABLE)|ANTIGRAVITY_QUOTA_AUTH_REQUIRED|WAKEUP_ACP_AUTH_REQUIRED)$/.test(code)
    || /^error_code=(invalid_grant|invalid_token): ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE$/.test(code)) return 'login';
  if (code === 'ANTIGRAVITY_ACP_REAUTHORIZE' || code === 'ANTIGRAVITY_INSUFFICIENT_SCOPE'
    || code === 'error_code=insufficient_scope: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE') return 'scope';
  if (/^ANTIGRAVITY_(QUOTA|UNIFIED)_CLI_(REQUIRED|OUTDATED)$/.test(code)) return 'install';
  if (/ANTIGRAVITY_CLI_PROBE_(TIMEOUT|IO|FAILED|INVALID_VERSION)$/.test(code)) return 'retry';
  if (code === 'ANTIGRAVITY_RENEWAL_FAILED' || code.endsWith('[transient_transport] agy usage')
    || /^ANTIGRAVITY_QUOTA_CLI_(TIMEOUT|USERINFO_CONNECTION_CLOSED)$/.test(code)) return 'retry';
  if (code === 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE') return 'region';
}

export class AntigravityRecoveryCancelled extends Error {}

export interface RecoveryRequest {
  accountId: string;
  kind: NonNullable<ReturnType<typeof recoveryKind>>;
  error: unknown;
  result: Promise<boolean>;
  finish: (resume: boolean) => void;
}

// The CLI accepts one browser authorization at a time. Concurrent models of the
// same account share a decision, but each resumes only its own failed action.
export const useAntigravityRecovery = create<RecoveryRequest[]>(() => []);

function requestRecovery(accountId: string, kind: RecoveryRequest['kind'], error: unknown) {
  const queue = useAntigravityRecovery.getState();
  const current = queue.find(item => item.accountId === accountId && item.kind === kind);
  if (current) return current.result;
  let resolve!: (resume: boolean) => void;
  const result = new Promise<boolean>(done => { resolve = done; });
  const request: RecoveryRequest = {
    accountId, kind, error, result,
    finish(resume) {
      const pending = useAntigravityRecovery.getState();
      if (pending[0] !== request) return;
      useAntigravityRecovery.setState(pending.slice(1), true);
      resolve(resume);
    },
  };
  useAntigravityRecovery.setState([...queue, request], true);
  return result;
}

export async function withAntigravityRecovery<T>(
  accountId: string | null | undefined,
  action: () => Promise<T>,
  active: (kind: RecoveryRequest['kind']) => boolean = () => true,
): Promise<T> {
  try {
    return await action();
  } catch (error) {
    const kind = recoveryKind(error);
    if (!accountId || !kind || !active(kind)) throw error;
    if (!await requestRecovery(accountId, kind, error) || !active(kind)) {
      throw new AntigravityRecoveryCancelled(String(error));
    }
    return action();
  }
}

// A single failed quota read is reported inline. Keep the normal recovery
// actions for missing CLI, expired credentials and explicit account restrictions.
export function withQuotaRecovery<T>(id: string, refresh: () => Promise<T>) {
  return withAntigravityRecovery(id, refresh, kind => kind !== 'retry');
}
