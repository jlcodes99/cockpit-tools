import {
  isCodexAgentIdentityAccount, isCodexApiKeyAccount, isCodexChatgptPlanAccount,
  isCodexPendingOAuthAccount, isCodexWebSessionAccount, type CodexAccount,
} from '../types/codex';
import { isCodexAccountReauthRequired, isCodexRefreshTokenReusedAccount } from './codexSwitchAuthFailure';

export type LoginMethod = 'client' | 'browser';
const results = ['pending', 'completed', 'skipped', 'failed', 'timeout', 'mismatch', 'missing', 'busy', 'proxy', 'closed'] as const;
export type LoginResult = (typeof results)[number];
export type LoginRow = { id: string; result: LoginResult };
export type LoginQueue = { method: LoginMethod; rows: LoginRow[] };
export type Interruption = 'pause' | 'cancel' | 'skip';
export type LoginAttempt = (method: LoginMethod, id: string, signal: AbortSignal) => Promise<LoginResult>;

export function needsQueuedLogin(account: CodexAccount): boolean {
  return !isCodexApiKeyAccount(account) && !isCodexAgentIdentityAccount(account)
    && !isCodexChatgptPlanAccount(account) && !isCodexWebSessionAccount(account)
    && !account.upstream_grok_account_id && !account.id.startsWith('codex_grok_')
    && (isCodexPendingOAuthAccount(account) || isCodexAccountReauthRequired(account)
      || isCodexRefreshTokenReusedAccount(account) || account.requires_reauth === true);
}

export function newLoginQueue(ids: Iterable<string>, method: LoginMethod = 'client'): LoginQueue {
  return { method, rows: [...new Set(ids)].map(id => ({ id, result: 'pending' })) };
}

export function failedLogin(row: LoginRow): boolean {
  return !['pending', 'completed', 'skipped'].includes(row.result);
}

export function retryFailedLogins(state: LoginQueue): LoginQueue {
  return { ...state, rows: state.rows.map(row => failedLogin(row) ? { id: row.id, result: 'pending' } : row) };
}

// Checkpoint only opaque IDs and fixed result codes. No URLs, login state, notes or raw errors.
export function restoreLoginQueue(value: string | null): LoginQueue | null {
  if (!value) return null;
  try {
    const parsed = JSON.parse(value);
    if (!['client', 'browser'].includes(parsed.method) || !Array.isArray(parsed.rows) || !parsed.rows.length) return null;
    const ids = new Set<string>();
    const rows: LoginRow[] = [];
    for (const { id, result } of parsed.rows) {
      if (typeof id !== 'string' || !id || ids.has(id) || !results.includes(result)) return null;
      rows.push({ id, result });
      ids.add(id);
    }
    return { method: parsed.method, rows };
  } catch { return null; }
}

export function loginFailure(error: unknown): LoginResult {
  const reason = String(error);
  if (/WORKSPACE_MISMATCH|账号邮箱不匹配|身份冲突|重新授权身份|账号已存在/.test(reason)) return 'mismatch';
  if (/CODEX_QUEUE_TARGET_CHANGED|目标账号不存在/.test(reason)) return 'missing';
  if (/SESSION_ACTIVE|_BUSY|PORT_IN_USE|已有一个官方登录/.test(reason)) return 'busy';
  if (/PROXY_|CATALOG_/.test(reason)) return 'proxy';
  if (/CODEX_TEMP_LOGIN_CLOSED/.test(reason)) return 'closed';
  if (/TIMEOUT|超时|timed out/i.test(reason)) return 'timeout';
  return 'failed';
}

export class SerialLogins {
  private current: AbortController | null = null;
  private interruption: Interruption | null = null;
  private running = false;

  interrupt(reason: Interruption) {
    if (!this.running || (this.interruption && reason === 'skip')) return;
    this.interruption = reason;
    this.current?.abort();
  }

  async run(
    initial: LoginQueue,
    attempt: LoginAttempt,
    update: (state: LoginQueue, active: string | null) => void,
  ): Promise<LoginQueue> {
    if (this.running) throw new Error('CODEX_QUEUE_BUSY');
    this.running = true;
    this.interruption = null;
    let state = initial;
    try {
      for (const [index, row] of initial.rows.entries()) {
        if (row.result !== 'pending') continue;
        this.current = new AbortController();
        update(state, row.id);
        let result: LoginResult;
        try {
          result = await attempt(initial.method, row.id, this.current.signal);
        } catch (error) {
          result = loginFailure(error);
        }
        const interrupted: Interruption | null = this.interruption;
        this.current = null;
        if (interrupted && result !== 'completed' && result !== 'busy') {
          result = interrupted === 'skip' ? 'skipped' : 'pending';
        }
        if (result !== 'pending') {
          const rows = state.rows.slice();
          rows[index] = { id: row.id, result };
          state = { ...state, rows };
        }
        if (interrupted === 'cancel') {
          state = newLoginQueue([], initial.method);
          break;
        }
        if (interrupted === 'pause' || result === 'busy' || result === 'pending') break;
        this.interruption = null;
      }
      return state;
    } finally {
      this.running = false;
      this.current = null;
      update(state, null);
    }
  }
}
