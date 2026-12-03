import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('model refresh invalidates saved account directories even on partial provider failure', async () => {
  const result = { modelsUpdated: true, pricesUpdated: true, modelError: null, priceError: null, workbuddyError: 'failed' };
  const calls: unknown[] = [];
  const h = loadHookModule(new URL('./codexLocalAccessService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async (command: string) => { calls.push(command); return result; } },
    '../utils/accountSyncEvents': { emitAccountsChanged: async (payload: unknown) => { calls.push(payload); } },
    '../stores/useCodexPathRecoveryStore': {},
  });
  assert.deepEqual(await h.exports.refreshCodexModelData(), result);
  assert.deepEqual(JSON.parse(JSON.stringify(calls)), ['codex_local_access_refresh_model_data', { platformId: 'codex', reason: 'model-catalog-refresh' }]);
  h.unmount();
});
