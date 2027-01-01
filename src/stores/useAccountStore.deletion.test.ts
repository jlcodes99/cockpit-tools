import test from 'node:test';
import assert from 'node:assert/strict';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { Account } from '../types/account';

test('a read completing during deletion cannot consume the final empty refresh', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  const saved = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: () => null, setItem: () => {}, removeItem: () => {},
  } });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    if (saved) Object.defineProperty(globalThis, 'localStorage', saved);
    else Reflect.deleteProperty(globalThis, 'localStorage');
  });
  const { useAccountStore } = await import('./useAccountStore');
  const item = { id: 'last', email: 'last@example.invalid' } as Account;
  for (const batch of [false, true]) {
    let releaseRead!: () => void;
    let finishDelete!: () => void;
    let reads = 0;
    mockIPC((cmd) => {
      if (cmd === 'list_accounts') {
        if (++reads === 1) return new Promise(resolve => { releaseRead = () => resolve([item]); });
        return [];
      }
      if (cmd === 'delete_account' || cmd === 'delete_accounts') {
        return new Promise<void>(resolve => { finishDelete = resolve; });
      }
      if (cmd === 'get_current_account' || cmd === 'plugin:event|emit') return null;
      throw new Error(cmd);
    });
    useAccountStore.setState({
      accounts: [item], currentAccount: item,
      currentAccountsByTarget: { antigravity: item, antigravity_ide: null },
    });
    const store = useAccountStore.getState();
    const reading = store.fetchAccounts({ fresh: true });
    const deleting = batch ? store.deleteAccounts([item.id]) : store.deleteAccount(item.id);
    releaseRead();
    await reading;
    finishDelete();
    await deleting;
    assert.deepEqual(useAccountStore.getState().accounts, []);
    assert.equal(useAccountStore.getState().currentAccountsByTarget.antigravity, null);
    assert.equal(reads, 2);
  }
});
