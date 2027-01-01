import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred } from '../../tests/helpers/reactHookHarness';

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

test('an overlapping list refresh cannot leave the last deleted account active or cached', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  let cache = '';
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: () => null,
    setItem: (key: string, value: string) => { if (key.endsWith('accounts.cache')) cache = value; },
    removeItem() {},
  } });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });
  const { useGitHubCopilotAccountStore: store } = await import('./useGitHubCopilotAccountStore');
  const started = deferred<void>();
  const list = deferred<unknown[]>();
  const events: string[] = [];
  let reads = 0;
  mockIPC((cmd, payload) => {
    if (cmd === 'plugin:event|emit') {
      events.push((payload as { event: string }).event);
      return;
    }
    if (cmd === 'delete_github_copilot_account') return;
    if (cmd === 'list_github_copilot_accounts') {
      if (++reads > 1) return [];
      started.resolve();
      return list.promise;
    }
    throw Error(cmd);
  });
  const accounts = [{ id: 'last' }] as ReturnType<typeof store.getState>['accounts'];
  store.setState({ accounts, currentAccountId: 'last' });
  const deletion = store.getState().deleteAccounts(['last']);
  await started.promise;
  await store.getState().fetchAccounts();
  list.resolve([]);
  await deletion;
  assert.deepEqual(store.getState().accounts, []);
  assert.equal(store.getState().currentAccountId, null);
  assert.equal(cache, '[]');
  assert.ok(events.includes('accounts:changed'));

  // A later, unrelated empty read must still preserve the last usable cache.
  store.setState({ accounts, currentAccountId: 'last' });
  await store.getState().fetchAccounts();
  assert.deepEqual(store.getState().accounts, accounts);
});

test('after a committed delete, a read failure preserves other rows but not the removed account', async t => {
  let cache = '';
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: () => null, removeItem() {},
    setItem(key: string, value: string) { if (key.endsWith('accounts.cache')) cache = value; },
  } });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });
  const { useGitHubCopilotAccountStore: store } = await import('./useGitHubCopilotAccountStore');
  const rows = [{ id: 'removed' }, { id: 'kept' }] as ReturnType<typeof store.getState>['accounts'];
  let committed = true;
  mockIPC(command => {
    if (command === 'plugin:event|emit') return;
    if (command === 'delete_github_copilot_account') {
      if (!committed) throw Error('not deleted');
      return;
    }
    if (command === 'list_github_copilot_accounts') throw Error('unavailable');
    throw Error(command);
  });
  store.setState({ accounts: rows, currentAccountId: 'removed' });
  await store.getState().deleteAccounts(['removed']);
  assert.match(store.getState().error ?? '', /unavailable/);
  assert.equal(store.getState().currentAccountId, null);
  assert.deepEqual(store.getState().accounts, [rows[1]]);
  assert.deepEqual(JSON.parse(cache).map((row: { id: string }) => row.id), ['kept']);
  committed = false;
  await assert.rejects(store.getState().deleteAccounts(['kept']), /not deleted/);
  assert.deepEqual(store.getState().accounts, [rows[1]]);
});

test('a synchronous refresh from a loading subscriber cannot make a list request await itself', async t => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
  const { useGitHubCopilotAccountStore: store } = await import('./useGitHubCopilotAccountStore');
  const current = deferred<unknown[]>();
  const stale = deferred<unknown[]>();
  let reads = 0;
  mockIPC(cmd => {
    if (cmd === 'get_provider_current_account_id') return 'restored';
    if (cmd === 'list_github_copilot_accounts') return ++reads === 1 ? current.promise : stale.promise;
    throw Error(cmd);
  });
  let nested: Promise<void> | undefined;
  const unsubscribe = store.subscribe((next, previous) => {
    if (next.loading && !previous.loading) nested = store.getState().fetchAccounts();
  });
  t.after(unsubscribe);
  const outer = store.getState().fetchAccounts();
  assert.ok(nested);
  stale.resolve([]);
  current.resolve([{ id: 'restored', email: 'again@example.invalid' }]);
  await Promise.all([outer, nested]);
  assert.equal(store.getState().currentAccountId, 'restored');
  assert.equal(store.getState().accounts[0].id, 'restored');
});
