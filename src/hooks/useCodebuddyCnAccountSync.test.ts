import assert from 'node:assert/strict';
import test from 'node:test';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { CURRENT_ACCOUNT_CHANGED_EVENT, type AccountSyncEventPayload } from '../utils/accountSyncEvents';

test('a desktop automation event refreshes the CodeBuddy CN current account from storage', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: { crypto: globalThis.crypto } });
  let mounted = false;
  t.after(() => {
    if (mounted) harness.unmount();
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });

  const account = (id: string) => ({ id, email: `${id}@example.test`, access_token: 'fixture', created_at: 1, last_used: 1 });
  const accounts = [account('a'), account('b')];
  let savedSelection = 'a';
  let listReads = 0;
  let selectionReads = 0;
  mockIPC((command, args) => {
    if (command === 'list_codebuddy_cn_accounts') {
      listReads += 1;
      return accounts;
    }
    if (command === 'get_provider_current_account_id') {
      assert.deepEqual(args, { platform: 'codebuddy_cn' });
      selectionReads += 1;
      return savedSelection;
    }
    assert.fail(`Unexpected command: ${command}`);
  }, { shouldMockEvents: true });

  const { useCodebuddyCnAccountStore: store } = await import('../stores/useCodebuddyCnAccountStore');
  const harness = loadHookModule(new URL('./useCodebuddyCnAccountSync.ts', import.meta.url), {
    '../stores/useCodebuddyCnAccountStore': { useCodebuddyCnAccountStore: store },
  });
  const dispatch = async (payload: AccountSyncEventPayload) => {
    await emit(CURRENT_ACCOUNT_CHANGED_EVENT, payload);
    await settlePromises();
  };
  await store.getState().fetchAccounts();
  harness.render(harness.exports.useCodebuddyCnAccountSync);
  mounted = true;
  await settlePromises();
  assert.equal(store.getState().currentAccountId, 'a');

  savedSelection = 'b';
  await dispatch({ platformId: 'workbuddy', reason: 'automation-switch', accountId: 'b' });
  await dispatch({ platformId: 'codebuddy_cn', reason: 'switch', accountId: 'b' });
  assert.equal(store.getState().currentAccountId, 'a');
  assert.equal(selectionReads, 1);

  await dispatch({ platformId: 'codebuddy_cn', reason: 'automation-switch', accountId: 'a' });
  assert.equal(store.getState().currentAccountId, 'b');
  assert.equal(listReads, 1);

  accounts.push(account('c'));
  savedSelection = 'c';
  await dispatch({ platformId: 'codebuddy_cn', reason: 'automation-switch', accountId: 'c' });
  assert.equal(store.getState().currentAccountId, 'c');
  assert.equal(listReads, 2);
});
