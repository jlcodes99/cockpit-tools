import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { startCodexTempLogin, cancelCodexTempLogin, type CodexTempLoginProgress } from './codexTempLoginService';
import { startCodexOAuthLogin, openCodexOAuthIncognitoWindow, completeCodexOAuthLogin, cancelCodexOAuthLogin } from './codexService';
import { loginFailure, type LoginAttempt, type LoginResult } from '../utils/codexAuthorizationQueue';

// Both official login methods expire after ten minutes. Leave time for the host to close
// the owned profile and read the final tokens even if the last event is lost.
const LOGIN_WAIT = 11 * 60_000;
const CLEANUP_WAIT = 30_000;

async function official(id: string, signal: AbortSignal): Promise<LoginResult> {
  let session = '';
  let settled = false;
  let finish!: (value: LoginResult) => void;
  const outcome = new Promise<LoginResult>(resolve => {
    finish = result => { settled = true; resolve(result); };
  });
  const early = new Map<string, CodexTempLoginProgress>();
  const receive = (event: CodexTempLoginProgress) => {
    if (!['completed', 'failed', 'cancelled'].includes(event.phase)) return;
    if (!session) { early.set(event.sessionId, event); return; }
    if (session !== event.sessionId || settled) return;
    if (event.phase === 'completed') finish(event.accountId === id ? 'completed' : 'mismatch');
    else finish(event.phase === 'cancelled' ? 'skipped' : loginFailure(event.error));
  };
  const off = await listen<CodexTempLoginProgress>('codex:queued-login-progress', event => receive(event.payload));
  let timeout: ReturnType<typeof setTimeout> | undefined;
  let cleanup: ReturnType<typeof setTimeout> | undefined;
  const stop = () => {
    if (!session || settled || cleanup) return;
    // The cancel command acknowledges a request, not the end of the login. Do not
    // open the next profile before the preceding client has actually closed.
    cleanup = setTimeout(() => finish('busy'), CLEANUP_WAIT);
    void cancelCodexTempLogin(session).catch(() => { if (!settled) finish('busy'); });
  };
  try {
    if (signal.aborted) return 'pending';
    session = (await startCodexTempLogin(id)).sessionId;
    const buffered = early.get(session);
    if (buffered) receive(buffered);
    early.clear();
    let expired = false;
    timeout = setTimeout(() => { expired = true; stop(); }, LOGIN_WAIT);
    signal.addEventListener('abort', stop, { once: true });
    if (signal.aborted) stop();
    const result = await outcome;
    return expired && result === 'skipped' ? 'timeout' : result;
  } finally {
    clearTimeout(timeout);
    clearTimeout(cleanup);
    signal.removeEventListener('abort', stop);
    off();
  }
}

async function browser(id: string, signal: AbortSignal): Promise<LoginResult> {
  const unsubscribe: UnlistenFn[] = [];
  let session = '';
  let exchanged = false;
  let settle!: (result: 'callback' | 'pending' | 'timeout' | 'failed') => void;
  const callback = new Promise<'callback' | 'pending' | 'timeout' | 'failed'>(resolve => { settle = resolve; });
  const stop = () => settle('pending');
  const timeout = setTimeout(() => settle('timeout'), LOGIN_WAIT);
  const watch = async (name: string, result: 'callback' | 'timeout' | 'failed') => {
    unsubscribe.push(await listen<{ loginId: string }>(name, event => {
      if (session && event.payload.loginId === session) settle(result);
    }));
  };
  try {
    await watch('codex-oauth-login-completed', 'callback');
    await watch('codex-oauth-login-timeout', 'timeout');
    await watch('codex-device-auth-error', 'failed');
    if (signal.aborted) return 'pending';
    const start = await startCodexOAuthLogin(undefined, id, true);
    session = start.loginId;
    if (signal.aborted) return 'pending';
    signal.addEventListener('abort', stop, { once: true });
    // The built-in private window can inherit the host's resolved per-account proxy.
    await openCodexOAuthIncognitoWindow(start.authUrl);
    const outcome = await callback;
    if (outcome !== 'callback') return outcome;
    if (signal.aborted) return 'pending';
    const account = await completeCodexOAuthLogin(session, id);
    exchanged = true;
    return account.id === id ? 'completed' : 'mismatch';
  } finally {
    clearTimeout(timeout);
    signal.removeEventListener('abort', stop);
    for (const off of unsubscribe) off();
    if (session && !exchanged) await cancelCodexOAuthLogin(session, 'queue');
  }
}

export const runQueuedLogin: LoginAttempt = (method, id, signal) =>
  method === 'client' ? official(id, signal) : browser(id, signal);
