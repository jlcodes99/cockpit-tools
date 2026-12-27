import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('a temporary latency timeout stays on the node, missing engines still request installation', async () => {
  const notices: string[] = [];
  const prerequisite = loadHookModule(new URL('../utils/codexProxyEnginePrerequisite.ts', import.meta.url), {}, {
    CustomEvent,
    window: { dispatchEvent: (event: CustomEvent<string>) => notices.push(event.detail) },
  }).exports;
  let error = new Error('PROXY_ENGINE_TIMEOUT');
  const catalog = loadHookModule(new URL('./codexProxyCatalogService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async () => { throw error; } },
    '../utils/codexProxyEnginePrerequisite': prerequisite,
  }).exports;
  const measure = () => catalog.measureProxyLatency('request', 'source', 'node', 'revision', 'group');
  await assert.rejects(measure(), (e: unknown) => e === error);
  assert.equal(catalog.catalogErrorKey(error), 'codex.proxy.engine.startTimeout');
  assert.deepEqual(notices, []);
  error = new Error('PROXY_ENGINE_MISSING');
  await assert.rejects(measure(), (e: unknown) => e === error);
  assert.deepEqual(notices, ['PROXY_ENGINE_MISSING']);
});
