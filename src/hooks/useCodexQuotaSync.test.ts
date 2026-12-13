import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import * as events from '../utils/accountSyncEvents';
import { splitCodexImportPayloads } from '../utils/codexJsonImportProgress';

test('a burst of Codex import completions shares one list read and catches up to the last quota', async (t) => {
  const firstRead = deferred<void>();
  const reads: number[] = [];
  let persisted = 0;
  const listeners = new Map<string, (event: { payload: events.AccountSyncEventPayload }) => void>();
  const store = {
    fetchAccounts: async () => {
      reads.push(persisted);
      if (reads.length === 1) await firstRead.promise;
    },
  };
  const hook = loadHookModule(new URL('./useCodexQuotaSync.ts', import.meta.url), {
    '../utils/durableUiSettings': { hydrateDurableUiSettings: async () => {} },
    '@tauri-apps/api/core': { invoke: async () => {} },
    '../stores/useCodexAccountStore': { useCodexAccountStore: { getState: () => store } },
    '../utils/currentAccountRefresh': { loadAccountRefreshOverrides: () => ({}) },
    '../utils/accountSyncEvents': events,
    '../utils/tauriEventListener': {
      subscribeTauriEvent: (name: string, callback: (event: { payload: events.AccountSyncEventPayload }) => void) => {
        listeners.set(name, callback);
        return () => listeners.delete(name);
      },
    },
  }, { window: new EventTarget() });
  hook.render(() => hook.exports.useCodexQuotaSync());
  t.after(() => hook.unmount());
  const publish = listeners.get(events.ACCOUNTS_CHANGED_EVENT)!;
  publish({ payload: { platformId: 'antigravity', reason: 'import-quota-refresh' } });
  publish({ payload: { platformId: 'codex', reason: 'other' } });
  assert.deepEqual(reads, []);
  const paste = JSON.stringify(Array.from({ length: 32 }, (_, i) => ({ id: 'fixture-' + i })));
  for (const _payload of splitCodexImportPayloads(paste)) {
    persisted++;
    publish({ payload: { platformId: 'codex', reason: 'import-quota-refresh' } });
  }
  assert.deepEqual(reads, [1]);
  firstRead.resolve();
  await settlePromises();
  assert.deepEqual(reads, [1, 32]);
});
