import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

test('Claude dashboard uses the returned quota_error and reloads the list once for a selection', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: () => null, setItem: () => {}, removeItem: () => {} },
  });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });
  const { useClaudeAccountStore } = await import('./useClaudeAccountStore');
  let reads = 0;
  const targets: string[] = [];
  mockIPC((command, args) => {
    if (command === 'list_claude_accounts') { reads++; return []; }
    if (command === 'get_provider_current_account_id') return null;
    assert.equal(command, 'refresh_claude_quota');
    const id = (args as { accountId: string }).accountId;
    targets.push(id);
    if (id === 'error') return { id, quota_error: { code: 'usage_failed', message: 'HTTP 503' } };
    return { id, quota_error: null };
  });
  const result = await useClaudeAccountStore.getState().refreshSelectedTokens(['error', 'other', 'other']);
  assert.deepEqual(result, { succeeded: 1, failed: 1, firstError: 'HTTP 503' });
  assert.deepEqual(targets, ['error', 'other']);
  assert.equal(reads, 1);
});

test('an account returned with a quota error is not a successful refresh and the previous balance stays usable', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
  const { useKiroAccountStore: store } = await import('./useKiroAccountStore');
  const row = { id: 'one', email: 'qa@example.invalid', credits_total: 75, credits_used: 25 };
  let failure: string | null = 'KIRO_USAGE_HTTP:503';
  let reads = 0;
  mockIPC(command => {
    const account = { ...row, quota_query_last_error: failure };
    if (command === 'refresh_kiro_token') return account;
    if (command === 'list_kiro_accounts') { reads++; return [account]; }
    if (command === 'get_provider_current_account_id') return row.id;
    throw new Error(command);
  });
  await assert.rejects(store.getState().refreshToken(row.id), /503/);
  assert.equal(store.getState().accounts[0].credits_used, 25);
  assert.equal(store.getState().accounts[0].quota_query_last_error, failure);
  failure = null;
  await store.getState().refreshToken(row.id);
  assert.equal(store.getState().accounts[0].quota_query_last_error, null);
  assert.equal(reads, 2);
});

test('Kiro reports the actual batch counts and one formatted error after reloading the account list', async t => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const { useKiroAccountStore: store } = await import('./useKiroAccountStore');
  let reads = 0;
  const accounts = [{ id: 'one', email: 'demo@example.invalid' }];
  mockIPC(command => {
    if (command === 'refresh_all_kiro_quotas') return { succeeded: 1, failed: 2, firstError: 'KIRO_USAGE_HTTP:503' };
    if (command === 'list_kiro_accounts') { reads++; return accounts; }
    if (command === 'get_provider_current_account_id') return null;
    throw Error(command);
  });
  assert.deepEqual(await store.getState().refreshAllTokens(), { succeeded: 1, failed: 2, firstError: 'HTTP 503' });
  assert.equal(reads, 1);
});
