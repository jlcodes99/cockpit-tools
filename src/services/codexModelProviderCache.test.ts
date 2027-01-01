import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred, settlePromises } from '../../tests/helpers/reactHookHarness';
import { invalidateCodexModelProviderCache, listCodexModelProviders } from './codexModelProviderService';

test('invalidating a pending provider read reloads before an old preset migration can write', async t => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  invalidateCodexModelProviderCache();
  t.after(() => {
    clearMocks();
    invalidateCodexModelProviderCache();
    Reflect.deleteProperty(globalThis, 'window');
  });
  const pending = deferred<string>();
  let reads = 0;
  let writes = 0;
  mockIPC(command => {
    if (command === 'load_codex_model_providers') return ++reads === 1 ? pending.promise : '[]';
    if (command === 'save_codex_model_providers') { writes++; return; }
    assert.fail(command);
  });
  const list = listCodexModelProviders();
  await settlePromises();
  invalidateCodexModelProviderCache();
  pending.resolve(JSON.stringify([{id:'preset_old', name:'old', baseUrl:'https://old.invalid/v1', apiKeys:[]}]));
  assert.deepEqual(await list, []);
  assert.deepEqual(await listCodexModelProviders(), []);
  assert.equal(reads, 2);
  assert.equal(writes, 0);
});
