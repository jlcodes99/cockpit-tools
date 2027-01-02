import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred } from '../../tests/helpers/reactHookHarness';
import type { CodexAccount } from '../types/codex';

async function setupStore(t: import('node:test').TestContext) {
  Object.defineProperty(globalThis, 'window', {
    configurable: true, value: { addEventListener: () => {} },
  });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: () => null, setItem: () => {}, removeItem: () => {} },
  });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'localStorage');
    Reflect.deleteProperty(globalThis, 'window');
  });
  const { useCodexAccountStore: store } = await import('./useCodexAccountStore');
  const initial = store.getState();
  t.after(() => store.setState(initial, true));
  return store;
}

test('pin completion keeps newer profile fields and never recreates a removed account', async (t) => {
  const store = await setupStore(t);
  const before = { id: 'pin', email: 'pin@example.invalid', pinned: false, tags: ['old'] } as CodexAccount;
  const after = { ...before, tags: ['new'] };
  store.setState({ accounts: [before], accountsLoaded: true, currentAccount: before });
  const saved = deferred<CodexAccount>();
  mockIPC((command) => {
    assert.equal(command, 'update_codex_account_pinned');
    return saved.promise;
  });
  const pin = store.getState().updateAccountPinned(before.id, true);
  store.setState({ accounts: [after], currentAccount: after });
  saved.resolve({ ...before, pinned: true });
  await pin;
  assert.deepEqual(store.getState().accounts, [{ ...after, pinned: true }]);
  assert.deepEqual(store.getState().currentAccount, { ...after, pinned: true });

  const removed = deferred<CodexAccount>();
  mockIPC(() => removed.promise);
  const unpin = store.getState().updateAccountPinned(before.id, false);
  store.setState({ accounts: [], currentAccount: null });
  removed.resolve(before);
  await unpin;
  assert.deepEqual(store.getState().accounts, []);
  assert.equal(store.getState().currentAccount, null);
});

test('freeze completion keeps newer profile fields and never recreates a removed account', async (t) => {
  const store = await setupStore(t);
  const before = { id: 'freeze', email: 'freeze@example.invalid', frozen: false, tags: ['old'] } as CodexAccount;
  const after = { ...before, tags: ['new'] };
  store.setState({ accounts: [before], accountsLoaded: true, currentAccount: before });
  const saved = deferred<CodexAccount>();
  mockIPC((command) => {
    assert.equal(command, 'update_codex_account_frozen');
    return saved.promise;
  });
  const freeze = store.getState().updateAccountFrozen(before.id, true);
  store.setState({ accounts: [after], currentAccount: after });
  saved.resolve({ ...before, frozen: true });
  await freeze;
  assert.deepEqual(store.getState().accounts, [{ ...after, frozen: true }]);
  assert.deepEqual(store.getState().currentAccount, { ...after, frozen: true });

  const removed = deferred<CodexAccount>();
  mockIPC(() => removed.promise);
  const unfreeze = store.getState().updateAccountFrozen(before.id, false);
  store.setState({ accounts: [], currentAccount: null });
  removed.resolve(before);
  await unfreeze;
  assert.deepEqual(store.getState().accounts, []);
  assert.equal(store.getState().currentAccount, null);
});

test('a saved Codex account releases the list spinner and cannot be replaced by a stale read', async (t) => {
  const store = await setupStore(t);
  const previous = { id: 'fixture', email: 'fixture@example.invalid', token_generation: 1 } as CodexAccount;
  const saved = { ...previous, token_generation: 2 };
  const pending = deferred<CodexAccount[]>();
  mockIPC((command) => {
    assert.equal(command, 'list_codex_accounts');
    return pending.promise;
  });
  store.setState({ accounts: [previous], accountsLoaded: true, currentAccount: previous });
  const reading = store.getState().fetchAccounts();
  assert.equal(store.getState().loading, true);
  store.getState().applyAccountSnapshot(saved);
  assert.equal(store.getState().loading, false);
  pending.resolve([previous]);
  await reading;
  assert.equal(store.getState().loading, false);
  assert.equal(store.getState().accounts[0].token_generation, 2);
  assert.equal(store.getState().currentAccount?.token_generation, 2);

  // A mutation during the very first load must still discover the other accounts.
  const first = deferred<CodexAccount[]>();
  const reloaded = deferred<CodexAccount[]>();
  const other = { ...saved, id: 'other' };
  let reads = 0;
  mockIPC(() => ++reads === 1 ? first.promise : reloaded.promise);
  store.setState({
    accountsLoaded: false, accounts: [], currentAccount: null,
    hydrateAccountProfilesIfNeeded: async () => {},
  });
  const cold = store.getState().fetchAccounts();
  store.getState().applyAccountSnapshot(saved);
  assert.equal(store.getState().accounts[0].token_generation, 2);
  first.resolve([previous]);
  await cold;
  assert.equal(reads, 2);
  reloaded.resolve([saved, other]);
  await new Promise<void>((resolve) => setImmediate(resolve));
  assert.equal(store.getState().loading, false);
  assert.deepEqual(store.getState().accounts.map((a) => a.id), ['fixture', 'other']);
});

test('gateway quota updates reach the matching card and preserve unrelated refresh errors', async (t) => {
  const store = await setupStore(t);
  const account = {
    id: 'gateway-a', email: 'a@example.invalid', account_id: 'workspace-a',
    usage_updated_at: 100, quota: { hourly_percentage: 83, weekly_percentage: 74 },
    quota_error: { message: 'refresh failed', timestamp: 99 },
  } as CodexAccount;
  const other = { ...account, id: 'gateway-b', email: 'b@example.invalid' };
  store.setState({ accounts: [account, other], accountsLoaded: true, currentAccount: account });
  const update = {
    account_id: account.id, remote_account_id: account.account_id, token_generation: 0,
    sequence: 2, usage_updated_at: 101, preserve_quota_error: true,
    quota: { hourly_percentage: 10, weekly_percentage: 74, hourly_reset_time: 500 },
  };
  store.getState().applyQuotaUpdate(update);
  const current = store.getState().currentAccount!;
  assert.deepEqual(current.quota, update.quota);
  assert.equal(current.quota_error, account.quota_error);
  assert.deepEqual(store.getState().accounts, [current, other]);
  store.getState().applyQuotaUpdate({ ...update, sequence: 1, quota: account.quota! });
  assert.equal(store.getState().currentAccount, current);
  store.getState().applyQuotaUpdate({ ...update, sequence: 3, preserve_quota_error: false });
  assert.equal(store.getState().currentAccount?.quota_error, undefined);
});
