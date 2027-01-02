import assert from 'node:assert/strict';
import test from 'node:test';
import { AntigravityPostSwitchLaunchError, formatAntigravitySwitchError } from '../utils/antigravitySwitchError';
import { AntigravityRecoveryCancelled, recoveryKind, useAntigravityRecovery, withAntigravityRecovery, withQuotaRecovery } from './antigravityRecovery';

test('only actionable login errors offer Google authorization', () => {
  for (const error of ['ANTIGRAVITY_UNIFIED_LOGIN_REQUIRED', 'ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE',
    'WAKEUP_ACP_AUTH_REQUIRED', 'Account error: ANTIGRAVITY_QUOTA_AUTH_REQUIRED',
    'ANTIGRAVITY_QUOTA_AUTH_REQUIRED\nError: Please sign in to view account usage.',
    'error_code=invalid_grant: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE\nGrant revoked.']) {
    assert.equal(recoveryKind(new Error(error)), 'login');
  }
  assert.equal(recoveryKind('ANTIGRAVITY_INSUFFICIENT_SCOPE'), 'scope');
  assert.equal(recoveryKind('error_code=insufficient_scope: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE'), 'scope');
  assert.equal(recoveryKind('ANTIGRAVITY_QUOTA_CLI_REQUIRED'), 'install');
  assert.equal(recoveryKind('ANTIGRAVITY_UNIFIED_CLI_OUTDATED'), 'install');
  assert.equal(recoveryKind('ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE'), 'region');
  assert.equal(recoveryKind('ANTIGRAVITY_QUOTA_CLI_TIMEOUT'), 'retry');
  assert.equal(recoveryKind('[transient_transport] agy usage'), 'retry');
  for (const error of [new AntigravityPostSwitchLaunchError('invalid_grant'), 'TOS_VIOLATION',
    'ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH', 'VALIDATION_REQUIRED', 'WAKEUP_ACP_TIMEOUT',
    'error_code=access_denied: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE',
    'error_code=invalid_client: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE',
    'ANTIGRAVITY_CLI_SWITCHED_TERMINAL_FAILED: invalid_grant',
    'AG_WAKEUP_ERROR_JSON:{"kind":"generic","message":"invalid_grant"}']) {
    assert.equal(recoveryKind(error), undefined);
  }
});

test('share one decision per account across model failures, serialize different accounts and ignore late decisions', async () => {
  const calls: string[] = [];
  const act = (id: string, model: string) => withAntigravityRecovery(id, async () => {
    const first = !calls.includes(model);
    calls.push(model);
    if (first) throw Error('WAKEUP_ACP_AUTH_REQUIRED');
    return model;
  });
  const work = Promise.allSettled([act('a', 'one'), act('a', 'two'), act('b', 'three')]);
  await Promise.resolve();
  const [a, b] = useAntigravityRecovery.getState();
  assert.deepEqual(useAntigravityRecovery.getState().map(item => item.accountId), ['a', 'b']);
  a.finish(true);
  a.finish(false);
  assert.equal(useAntigravityRecovery.getState()[0], b);
  b.finish(false);
  const results = await work;
  assert.deepEqual(calls, ['one', 'two', 'three', 'one', 'two']);
  assert.equal(results[2].status, 'rejected');
  assert.ok(results[2].reason instanceof AntigravityRecoveryCancelled);
  assert.equal(useAntigravityRecovery.getState().length, 0);
});

test('no replay for a cancelled wakeup or an unidentified account, and no retry loop', async () => {
  let active = true;
  let calls = 0;
  const action = async () => { calls++; throw Error('invalid_grant'); };
  await assert.rejects(withAntigravityRecovery(undefined, action), /invalid_grant/);
  const cancelled = withAntigravityRecovery('a', action, () => active);
  await Promise.resolve();
  active = false;
  useAntigravityRecovery.getState()[0].finish(true);
  await assert.rejects(cancelled, AntigravityRecoveryCancelled);
  const retry = withAntigravityRecovery('a', action);
  await Promise.resolve();
  useAntigravityRecovery.getState()[0].finish(true);
  await assert.rejects(retry, /invalid_grant/);
  assert.equal(calls, 4);
  assert.deepEqual(useAntigravityRecovery.getState(), []);
});

test('agy probe failures offer retry and never claim the CLI is outdated', () => {
  const t = ((key: string) => key) as Parameters<typeof formatAntigravitySwitchError>[0];
  for (const [reason, key] of Object.entries({
    TIMEOUT: 'cliProbeTimeout', INVALID_VERSION: 'cliProbeInvalidVersion',
    IO: 'cliProbeFailed', FAILED: 'cliProbeFailed',
  })) {
    const error = new Error(`Token: ANTIGRAVITY_CLI_PROBE_${reason}`);
    assert.equal(recoveryKind(error), 'retry');
    assert.equal(formatAntigravitySwitchError(t, error), `accounts.oauth.${key}`);
  }
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_UNIFIED_CLI_OUTDATED'), 'accounts.oauth.unifiedCliOutdated');
});


test('quota-only recovery skips transient retry prompts and retains CLI setup actions', async () => {
  for (const reason of ['ANTIGRAVITY_QUOTA_CLI_USERINFO_CONNECTION_CLOSED', 'ANTIGRAVITY_QUOTA_CLI_TIMEOUT']) {
    await assert.rejects(withQuotaRecovery('a', async () => { throw Error(reason); }), new RegExp(reason));
    assert.equal(useAntigravityRecovery.getState().length, 0);
  }
  const prompt = withQuotaRecovery('a', async () => { throw Error('ANTIGRAVITY_QUOTA_CLI_REQUIRED'); });
  await Promise.resolve();
  const request = useAntigravityRecovery.getState()[0];
  assert.equal(request.kind, 'install');
  request.finish(false);
  await assert.rejects(prompt, AntigravityRecoveryCancelled);
});
