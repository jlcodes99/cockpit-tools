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
