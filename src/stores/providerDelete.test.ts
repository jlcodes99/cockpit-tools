import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

test('a failed batch delete reloads the actual list once and keeps the original failure', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: () => null, setItem: () => {}, removeItem: () => {} },
  });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });
  const { useGitHubCopilotAccountStore: store } = await import('./useGitHubCopilotAccountStore');
  let reads = 0;
  const events: string[] = [];
  mockIPC((command, payload) => {
    if (command === 'plugin:event|emit') {
      events.push((payload as { event: string }).event);
      return;
    }
    if (command === 'list_github_copilot_accounts') { reads++; return []; }
    if (command === 'delete_github_copilot_accounts') throw new Error('cleanup pending');
    if (command === 'get_provider_current_account_id') return null;
    throw new Error(command);
  });
  store.setState({ accounts: [{ id: 'a' }, { id: 'b' }] as ReturnType<typeof store.getState>['accounts'] });
  await assert.rejects(store.getState().deleteAccounts(['a', 'b']), /cleanup pending/);
  assert.equal(reads, 1);
  assert.deepEqual(store.getState().accounts, []);
  assert.deepEqual(events, ['accounts:changed']);
});
