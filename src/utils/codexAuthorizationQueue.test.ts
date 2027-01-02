import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { emit } from '@tauri-apps/api/event';
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks';
import type { CodexAccount } from '../types/codex';
import { runQueuedLogin } from '../services/codexQueuedLogin';
import { deferred, settlePromises } from '../../tests/helpers/reactHookHarness';
import { failedLogin, loginFailure, needsQueuedLogin, newLoginQueue, restoreLoginQueue, retryFailedLogins,
  SerialLogins, type LoginQueue, type LoginResult } from './codexAuthorizationQueue';

function setup(t: TestContext, ipc: Parameters<typeof mockIPC>[0]) {
  Object.defineProperty(globalThis, 'window', { value: { crypto: globalThis.crypto }, configurable: true });
  mockIPC(ipc, { shouldMockEvents: true });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
}

test('the selection excludes valid logins and unsupported account types, even with stale flags', () => {
  const first = { id: 'pending', authorization_status: 'pending' } as CodexAccount;
  const expired = { id: 'expired', requires_reauth: true } as CodexAccount;
  assert.ok(needsQueuedLogin(first));
  assert.ok(needsQueuedLogin(expired));
  for (const account of [
    { id: 'healthy', tokens: { access_token: 'saved' } },
    { ...expired, token_source_mode: 'chatgpt_web_session' },
    { ...expired, auth_mode: 'apikey' }, { ...expired, upstream_grok_account_id: 'other' },
    { ...expired, agent_identity: { agent_runtime_id: 'id' } },
  ]) assert.ok(!needsQueuedLogin(account as CodexAccount));
});

test('queue restores only IDs and result codes and never replays finished entries', async () => {
  const restored = restoreLoginQueue(JSON.stringify({ method: 'client', rows: [
    { id: 'a', result: 'completed', note: 'private' }, { id: 'b', result: 'mismatch', error: 'private' },
    { id: 'c', result: 'skipped' }, { id: 'd', result: 'pending' },
  ] }))!;
  assert.doesNotMatch(JSON.stringify(restored), /private/);
  assert.equal(restoreLoginQueue('{}'), null);
  assert.equal(restoreLoginQueue(JSON.stringify({ ...restored, rows: [restored.rows[0], restored.rows[0]] })), null);
  const seen: string[] = [];
  const attempt = async (_: unknown, id: string) => { seen.push(id); return 'completed' as const; };
  const runner = new SerialLogins();
  const done = await runner.run(restored, attempt, () => {});
  assert.deepEqual(seen, ['d']);
  assert.equal(done.rows.filter(failedLogin).length, 1);
  await runner.run(retryFailedLogins(done), attempt, () => {});
  assert.deepEqual(seen, ['d', 'b']);
  assert.equal(loginFailure('CODEX_OAUTH_RESTART_REQUIRED: CODEX_OAUTH_WORKSPACE_MISMATCH'), 'mismatch');
  assert.equal(loginFailure('CODEX_OAUTH_RESTART_REQUIRED: 重新授权账号邮箱不匹配: ab'), 'mismatch');
});

test('pause retains the interrupted target, skips advance once, and a late commit wins cancellation', async () => {
  for (const action of ['pause', 'skip', 'cancel'] as const) {
    const runner = new SerialLogins();
    const finish = deferred<LoginResult>();
    const started: string[] = [];
    const initial = newLoginQueue(['a', 'a', 'b']);
    const first = runner.run(initial, async (_, id) => {
      started.push(id);
      return id === 'a' ? finish.promise : 'completed';
    }, () => {});
    await assert.rejects(runner.run(initial, runQueuedLogin, () => {}), /QUEUE_BUSY/);
    runner.interrupt(action);
    assert.deepEqual(started, ['a']);
    finish.resolve('skipped');
    const saved = await first;
    assert.deepEqual(saved.rows.map(r => r.result),
      action === 'pause' ? ['pending', 'pending'] : action === 'skip' ? ['skipped', 'completed'] : []);
    assert.deepEqual(started, action === 'skip' ? ['a', 'b'] : ['a']);
  }
  const runner = new SerialLogins();
  const result = await runner.run(newLoginQueue(['one', 'two']), async () => {
    runner.interrupt('pause');
    return 'completed';
  }, () => {});
  assert.deepEqual(result.rows.map(r => r.result), ['completed', 'pending']);
});

test('queued client waits for the matching terminal event after skip, including early completion', async t => {
  const launches: string[] = [];
  const cancelled = deferred<void>();
  const event = 'codex:queued-login-progress';
  setup(t, async (cmd, raw) => {
    const payload = raw as Record<string, string>;
    if (cmd === 'start_codex_temp_login') {
      const id = payload.queueTarget;
      launches.push(id);
      if (id === 'b') await emit(event, { sessionId: id, accountId: id, phase: 'completed' });
      return { sessionId: id };
    }
    if (cmd === 'cancel_codex_temp_login') {
      assert.equal(payload.sessionId, 'a');
      cancelled.resolve();
      return;
    }
    assert.fail(cmd);
  });
  const runner = new SerialLogins();
  const task = runner.run(newLoginQueue(['a', 'b']), runQueuedLogin, () => {});
  await settlePromises();
  await emit(event, { sessionId: 'stale', accountId: 'a', phase: 'completed' });
  runner.interrupt('skip');
  await cancelled.promise;
  await emit(event, { sessionId: 'a', phase: 'closing' });
  assert.deepEqual(launches, ['a']);
  await emit(event, { sessionId: 'a', phase: 'cancelled' });
  const saved = await task;
  assert.deepEqual(launches, ['a', 'b']);
  assert.deepEqual(saved.rows.map(r => r.result), ['skipped', 'completed']);
});

test('queued OAuth scopes callbacks, exchange and cleanup to one login at a time', async t => {
  const calls: string[] = [];
  let id = '';
  setup(t, async (cmd, raw) => {
    const args = raw as Record<string, unknown>;
    if (cmd === 'codex_oauth_login_start') {
      assert.equal(args.queued, true);
      id = String(args.reauthAccountId);
      calls.push('start-' + id);
      return { loginId: 'L' + id, authUrl: 'https://fixture.invalid/' + id };
    }
    if (cmd === 'codex_oauth_open_incognito_window') {
      await emit('codex-oauth-login-completed', { loginId: 'stale' });
      await emit('codex-oauth-login-completed', { loginId: 'L' + id });
      return;
    }
    if (cmd === 'codex_oauth_login_completed') {
      assert.equal(args.loginId, 'L' + id);
      assert.equal(args.reauthAccountId, id);
      calls.push('exchange-' + id);
      if (id === 'a') throw new Error('CODEX_OAUTH_RESTART_REQUIRED: CODEX_OAUTH_WORKSPACE_MISMATCH');
      return { id };
    }
    if (cmd === 'codex_oauth_login_cancel') {
      calls.push('cancel-' + args.loginId);
      return;
    }
    assert.fail(cmd);
  });
  const snapshots: LoginQueue[] = [];
  const state = await new SerialLogins().run(newLoginQueue(['a', 'b'], 'browser'), runQueuedLogin, value => snapshots.push(value));
  assert.deepEqual(calls, ['start-a', 'exchange-a', 'cancel-La', 'start-b', 'exchange-b']);
  assert.deepEqual(state.rows.map(r => r.result), ['mismatch', 'completed']);
  assert.equal(snapshots[0].rows[0].result, 'pending');
});
