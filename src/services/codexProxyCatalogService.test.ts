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
  assert.equal(catalog.catalogErrorKey(error), 'codex.proxy.operationTimeout');
  assert.equal(catalog.catalogErrorKey('PROXY_PROBE_TIMEOUT'), 'codex.proxy.probeTimeout');
  await assert.rejects(catalog.probeProxyCatalog('id', 'source', 'node', {}), (e: unknown) => e === error);
  assert.deepEqual(notices, []);
  error = new Error('PROXY_ENGINE_MISSING');
  await assert.rejects(measure(), (e: unknown) => e === error);
  assert.deepEqual(notices, ['PROXY_ENGINE_MISSING']);
});

test('proxy preflight timeouts neither mark the engine broken nor open the installer', async () => {
  const notices: string[] = [];
  const prerequisite = loadHookModule(new URL('../utils/codexProxyEnginePrerequisite.ts', import.meta.url), {}, {
    CustomEvent,
    window: { dispatchEvent: (event: CustomEvent<string>) => notices.push(event.detail) },
  }).exports;
  let fail = false;
  const engine = loadHookModule(new URL('./codexProxyEngineService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: () => fail ? Promise.reject('ENGINE_INSTALL_VERIFY') : new Promise(() => {}) },
    '../utils/codexProxyEnginePrerequisite': prerequisite,
  }, { setTimeout: (callback: () => void) => setImmediate(callback) }).exports;
  for (const start of [() => engine.preflightCodexProxyEngine(), () => engine.preflightCodexProxyInstance('default')]) {
    await assert.rejects(start(), (error: unknown) => {
      assert.equal(prerequisite.proxyEnginePrerequisiteCode(error), null);
      assert.equal(prerequisite.proxyEnginePrerequisiteKey(error), 'codex.proxy.operationTimeout');
      return true;
    });
  }
  assert.equal(engine.engineInstallErrorKey('ENGINE_INSTALL_START_TIMEOUT'), 'codex.proxy.engine.startTimeout');
  assert.equal(prerequisite.proxyEnginePrerequisiteKey('PROXY_ENGINE_TIMEOUT unrelated'), null);
  assert.deepEqual(notices, []);
  fail = true;
  await assert.rejects(engine.preflightCodexProxyEngine(), (e: unknown) => e === 'ENGINE_INSTALL_VERIFY');
  assert.deepEqual(notices, ['ENGINE_INSTALL_VERIFY']);
});
